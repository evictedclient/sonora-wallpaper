use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};

use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::model::{
    LayerKind, WallpaperDoc, MAX_ASSET_BYTES, MAX_PACKAGE_BYTES, MAX_SHADER_BYTES,
};
use crate::validate::{doc_has_audio_reactivity, validate_document};

const MANIFEST_NAME: &str = "wallpaper.json";
const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 64;

#[derive(Debug, Error)]
pub enum PackageError {
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("package is too large ({0} bytes; limit is {1} bytes)")]
    TooLarge(usize, usize),
    #[error("invalid package archive: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("package I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid package: {0}")]
    Invalid(String),
}

#[derive(Clone, Debug)]
pub struct UnpackedPackage {
    pub doc: WallpaperDoc,
    /// Referenced asset name -> bytes.
    pub assets: BTreeMap<String, Vec<u8>>,
}

fn safe_asset_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('/')
        && !name.contains('\\')
        && name.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
        && !name.contains(':')
}

fn referenced_assets(doc: &WallpaperDoc) -> Result<BTreeSet<String>, PackageError> {
    let mut out = BTreeSet::new();
    for layer in &doc.layers {
        if let LayerKind::Image { asset } = &layer.kind {
            if !safe_asset_name(asset) {
                return Err(PackageError::Invalid(format!("unsafe image asset path `{asset}`")));
            }
            out.insert(asset.clone());
        }
    }
    Ok(out)
}

/// Validate and pack a wallpaper document plus its referenced image assets
/// into a `.sonora` archive (ZIP with `wallpaper.json` and `assets/*`).
/// Packages without an audio-driven output are rejected.
pub fn pack_document(doc: &WallpaperDoc, assets: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, PackageError> {
    validate_document(doc).map_err(|e| PackageError::Validation(e.to_string()))?;
    if !doc_has_audio_reactivity(doc) {
        return Err(PackageError::Validation(
            "Wallpaper has no audio-driven output. Connect an audio node to a layer or post slot before exporting.".into(),
        ));
    }
    for layer in &doc.layers {
        if let LayerKind::Shader { source } = &layer.kind {
            if source.len() > MAX_SHADER_BYTES {
                return Err(PackageError::Invalid(format!("layer `{}` shader is too large", layer.id)));
            }
        }
    }
    let needed = referenced_assets(doc)?;
    let mut total = 0usize;
    for name in &needed {
        let Some(bytes) = assets.get(name) else {
            return Err(PackageError::Invalid(format!("missing image asset `{name}`")));
        };
        if bytes.len() > MAX_ASSET_BYTES {
            return Err(PackageError::TooLarge(bytes.len(), MAX_ASSET_BYTES));
        }
        total += bytes.len();
    }
    total += 4096;
    if total > MAX_PACKAGE_BYTES {
        return Err(PackageError::TooLarge(total, MAX_PACKAGE_BYTES));
    }

    let manifest = serde_json::to_vec_pretty(doc).map_err(|e| PackageError::Invalid(format!("cannot serialise document: {e}")))?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file(MANIFEST_NAME, options)?;
    writer.write_all(&manifest)?;
    for name in &needed {
        let bytes = &assets[name];
        writer.start_file(format!("assets/{name}"), options)?;
        writer.write_all(bytes)?;
    }
    let cursor = writer.finish()?;
    let bytes = cursor.into_inner();
    if bytes.len() > MAX_PACKAGE_BYTES {
        return Err(PackageError::TooLarge(bytes.len(), MAX_PACKAGE_BYTES));
    }
    Ok(bytes)
}

/// Parse, validate and unzip a `.sonora` package. Enforces entry, size,
/// path and shader limits before returning any data.
pub fn unpack_package(bytes: &[u8]) -> Result<UnpackedPackage, PackageError> {
    if bytes.len() > MAX_PACKAGE_BYTES {
        return Err(PackageError::TooLarge(bytes.len(), MAX_PACKAGE_BYTES));
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    if archive.len() > MAX_ENTRIES {
        return Err(PackageError::Invalid(format!("too many archive entries ({})", archive.len())));
    }
    let mut manifest: Option<Vec<u8>> = None;
    let mut assets: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total_uncompressed = 0usize;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let raw_name = file.name().to_string();
        if file.is_dir() {
            continue;
        }
        if raw_name.contains('\\') || raw_name.starts_with('/') || raw_name.contains("..") {
            return Err(PackageError::Invalid(format!("unsafe entry path `{raw_name}`")));
        }
        let declared = file.size() as usize;
        let take_limit = if raw_name == MANIFEST_NAME { MAX_MANIFEST_BYTES } else { MAX_ASSET_BYTES };
        if declared > take_limit {
            return Err(PackageError::TooLarge(declared, take_limit));
        }
        let mut data = Vec::with_capacity(declared.min(1 << 20));
        let read = (&mut file).take((take_limit + 1) as u64).read_to_end(&mut data)?;
        if read > take_limit {
            return Err(PackageError::TooLarge(read, take_limit));
        }
        total_uncompressed += data.len();
        if total_uncompressed > MAX_PACKAGE_BYTES {
            return Err(PackageError::TooLarge(total_uncompressed, MAX_PACKAGE_BYTES));
        }

        if raw_name == MANIFEST_NAME {
            if manifest.is_some() {
                return Err(PackageError::Invalid("duplicate wallpaper.json".into()));
            }
            manifest = Some(data);
        } else if let Some(asset) = raw_name.strip_prefix("assets/") {
            if !safe_asset_name(asset) {
                return Err(PackageError::Invalid(format!("unsafe asset name `{asset}`")));
            }
            let lower = asset.to_ascii_lowercase();
            if !(lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")) {
                return Err(PackageError::Invalid(format!("asset `{asset}` must be a .png or .jpg image")));
            }
            if assets.insert(asset.to_string(), data).is_some() {
                return Err(PackageError::Invalid(format!("duplicate asset `{asset}`")));
            }
        } else {
            return Err(PackageError::Invalid(format!("unexpected archive entry `{raw_name}`")));
        }
    }

    let manifest = manifest.ok_or_else(|| PackageError::Invalid("missing wallpaper.json".into()))?;
    let doc: WallpaperDoc = serde_json::from_slice(&manifest)
        .map_err(|e| PackageError::Invalid(format!("cannot parse wallpaper.json: {e}")))?;
    validate_document(&doc).map_err(|e| PackageError::Validation(e.to_string()))?;
    if !doc_has_audio_reactivity(&doc) {
        return Err(PackageError::Validation(
            "Wallpaper has no audio-driven output, so it is not a music-reactive Sonora wallpaper.".into(),
        ));
    }
    let needed = referenced_assets(&doc)?;
    let mut used = BTreeMap::new();
    for name in needed {
        match assets.remove(&name) {
            Some(bytes) => {
                used.insert(name, bytes);
            }
            None => return Err(PackageError::Invalid(format!("package is missing image asset `{name}`"))),
        }
    }
    Ok(UnpackedPackage { doc, assets: used })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::tests::minimal_doc;

    #[test]
    fn round_trip_package() {
        let doc = minimal_doc();
        let bytes = pack_document(&doc, &BTreeMap::new()).unwrap();
        let unpacked = unpack_package(&bytes).unwrap();
        assert_eq!(unpacked.doc, doc);
        assert!(unpacked.assets.is_empty());
    }

    #[test]
    fn round_trip_with_image_asset() {
        let mut doc = minimal_doc();
        doc.layers.push(crate::model::Layer {
            id: "photo".into(),
            name: "Photo".into(),
            visible: false,
            blend: crate::model::BlendMode::Alpha,
            transform: Default::default(),
            palette: ["#000000".into(), "#ffffff".into(), "#ffffff".into(), "#ffffff".into()],
            kind: LayerKind::Image { asset: "backdrop.png".into() },
        });
        let mut assets = BTreeMap::new();
        assets.insert("backdrop.png".to_string(), vec![1, 2, 3, 4]);
        let bytes = pack_document(&doc, &assets).unwrap();
        let unpacked = unpack_package(&bytes).unwrap();
        assert_eq!(unpacked.assets["backdrop.png"], vec![1, 2, 3, 4]);
    }

    #[test]
    fn rejects_missing_asset_and_non_reactive_package() {
        let mut doc = minimal_doc();
        doc.layers.push(crate::model::Layer {
            id: "photo".into(),
            name: "Photo".into(),
            visible: true,
            blend: crate::model::BlendMode::Alpha,
            transform: Default::default(),
            palette: ["#000000".into(), "#ffffff".into(), "#ffffff".into(), "#ffffff".into()],
            kind: LayerKind::Image { asset: "missing.png".into() },
        });
        let err = pack_document(&doc, &BTreeMap::new()).unwrap_err();
        assert!(err.to_string().contains("missing image asset"), "{err}");

        let mut plain = minimal_doc();
        plain.graph.outputs[0].node = None;
        let err = pack_document(&plain, &BTreeMap::new()).unwrap_err();
        assert!(err.to_string().contains("no audio-driven output"), "{err}");
    }

    #[test]
    fn rejects_zip_with_extra_entries() {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.start_file("wallpaper.json", options).unwrap();
        writer.write_all(b"{}").unwrap();
        writer.start_file("run.exe", options).unwrap();
        writer.write_all(b"MZ").unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        let err = unpack_package(&bytes).unwrap_err();
        assert!(err.to_string().contains("unexpected archive entry"), "{err}");
    }
}
