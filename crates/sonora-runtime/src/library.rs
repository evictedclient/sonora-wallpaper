//! On-disk library: built-in wallpapers, user wallpapers, packages, settings
//! and cached thumbnails.
//!
//! Layout of the data folder (`%APPDATA%\Sonora` by default, or the folder in
//! `SONORA_DATA_DIR`):
//!
//! ```text
//! settings.json
//! wallpapers/<id>/wallpaper.json
//! wallpapers/<id>/assets/<image files>
//! thumbnails/<id>.jpg
//! status.json          (written by the worker)
//! logs/worker.log
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sonora_core::validate::is_valid_id;
use sonora_core::{
    pack_document, unpack_package, validate_document, LayerKind, ParamMap, WallpaperDoc,
    WallpaperSummary,
};
use sonora_wallpapers::{
    builtin_by_id, builtins, is_builtin_id, DEFAULT_WALLPAPER_ID, STARTER_TEMPLATE_ID,
};

const SETTINGS_FILE: &str = "settings.json";

#[derive(Clone, Debug)]
pub struct LoadedWallpaper {
    pub doc: WallpaperDoc,
    /// Image assets keyed by the relative asset name used in image layers.
    pub assets: BTreeMap<String, Vec<u8>>,
    pub builtin: bool,
}

/// Resolve the data folder. `SONORA_DATA_DIR` overrides `%APPDATA%\Sonora`.
pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SONORA_DATA_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("Sonora");
        }
    }
    PathBuf::from("sonora-data")
}

/// A wallpaper id that is safe to use as a folder name: lowercase letters,
/// digits, hyphen and underscore, 2–64 characters.
fn sanitize_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' {
            out.push(c);
        } else if c == ' ' {
            out.push('-');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let out = out.trim_matches(['-', '_']).to_string();
    if out.len() < 2 {
        "wallpaper".to_string()
    } else if out.as_bytes()[0].is_ascii_digit() {
        let mut prefixed = format!("w-{out}");
        prefixed.truncate(64);
        prefixed.trim_end_matches(['-', '_']).to_string()
    } else {
        out
    }
}

fn safe_asset_rel(asset: &str) -> bool {
    !asset.is_empty()
        && asset.len() <= 128
        && !asset.starts_with('/')
        && !asset.contains('\\')
        && !asset.contains(':')
        && asset
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

fn is_image_asset(asset: &str) -> bool {
    let lower = asset.to_ascii_lowercase();
    lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

fn referenced_assets(doc: &WallpaperDoc) -> Vec<String> {
    let mut out: Vec<String> = doc
        .layers
        .iter()
        .filter_map(|l| match &l.kind {
            LayerKind::Image { asset } => Some(asset.clone()),
            _ => None,
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("file")
    ));
    fs::write(&tmp, bytes).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Windows can refuse a rename over a locked file; fall back to a
            // direct write and clean up the temporary file.
            let _ = fs::remove_file(&tmp);
            fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
        }
    }
}

#[derive(Clone, Debug)]
pub struct Library {
    dir: PathBuf,
}

impl Library {
    /// Open (and create if needed) a library folder.
    pub fn new(dir: impl Into<PathBuf>) -> Result<Self, String> {
        let lib = Self { dir: dir.into() };
        fs::create_dir_all(lib.wallpapers_dir())
            .map_err(|e| format!("cannot create library folder {}: {e}", lib.dir.display()))?;
        fs::create_dir_all(lib.thumbnails_dir())
            .map_err(|e| format!("cannot create thumbnail folder: {e}"))?;
        fs::create_dir_all(lib.logs_dir()).map_err(|e| format!("cannot create log folder: {e}"))?;
        Ok(lib)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn wallpapers_dir(&self) -> PathBuf {
        self.dir.join("wallpapers")
    }

    pub fn thumbnails_dir(&self) -> PathBuf {
        self.dir.join("thumbnails")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.dir.join("logs")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dir.join(SETTINGS_FILE)
    }

    pub fn status_path(&self) -> PathBuf {
        self.dir.join("status.json")
    }

    pub fn stop_path(&self) -> PathBuf {
        self.dir.join("worker.stop")
    }

    pub fn worker_log_path(&self) -> PathBuf {
        self.logs_dir().join("worker.log")
    }

    fn user_dir(&self, id: &str) -> PathBuf {
        self.wallpapers_dir().join(id)
    }

    fn user_manifest_path(&self, id: &str) -> PathBuf {
        self.user_dir(id).join("wallpaper.json")
    }

    pub fn is_user_wallpaper(&self, id: &str) -> bool {
        is_valid_id(id) && self.user_manifest_path(id).is_file()
    }

    /// True when the id exists as a built-in or a user wallpaper.
    pub fn exists(&self, id: &str) -> bool {
        is_builtin_id(id) || self.is_user_wallpaper(id)
    }

    /// All built-ins (in display order) followed by user wallpapers sorted by
    /// name. Corrupted user folders are skipped instead of breaking the list.
    pub fn list(&self) -> Vec<WallpaperSummary> {
        let mut out: Vec<WallpaperSummary> = builtins()
            .into_iter()
            .map(|doc| {
                let mut s = doc.summary();
                s.builtin = true;
                s
            })
            .collect();

        let mut user: Vec<WallpaperSummary> = Vec::new();
        if let Ok(entries) = fs::read_dir(self.wallpapers_dir()) {
            for entry in entries.flatten() {
                let path = entry.path().join("wallpaper.json");
                if !path.is_file() {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&path) else { continue };
                let Ok(doc) = serde_json::from_str::<WallpaperDoc>(&text) else { continue };
                let mut s = doc.summary();
                s.builtin = false;
                s.modified = false;
                // The folder name is the storage key; keep the summary id in
                // sync with it even if the folder was renamed by hand.
                if let Some(folder) = entry.file_name().to_str() {
                    if folder != s.id && !is_builtin_id(folder) && is_valid_id(folder) {
                        s.id = folder.to_string();
                    }
                }
                user.push(s);
            }
        }
        user.sort_by_key(|a| a.name.to_lowercase());
        out.extend(user);
        out
    }

    /// Load a wallpaper document and the image assets it references.
    pub fn load(&self, id: &str) -> Result<LoadedWallpaper, String> {
        if id == STARTER_TEMPLATE_ID {
            let doc = sonora_wallpapers::starter_template();
            return Ok(LoadedWallpaper {
                doc,
                assets: BTreeMap::new(),
                builtin: true,
            });
        }
        if let Some(doc) = builtin_by_id(id) {
            return Ok(LoadedWallpaper {
                doc,
                assets: BTreeMap::new(),
                builtin: true,
            });
        }
        if !is_valid_id(id) {
            return Err(format!("invalid wallpaper id `{id}`"));
        }
        let path = self.user_manifest_path(id);
        let text = fs::read_to_string(&path).map_err(|e| format!("wallpaper `{id}` not found: {e}"))?;
        let doc: WallpaperDoc =
            serde_json::from_str(&text).map_err(|e| format!("wallpaper `{id}` is damaged: {e}"))?;
        let mut assets = BTreeMap::new();
        let assets_dir = self.user_dir(id).join("assets");
        for name in referenced_assets(&doc) {
            if !safe_asset_rel(&name) {
                return Err(format!("wallpaper `{id}` references an unsafe asset path `{name}`"));
            }
            let bytes = fs::read(assets_dir.join(&name))
                .map_err(|e| format!("wallpaper `{id}` is missing asset `{name}`: {e}"))?;
            assets.insert(name, bytes);
        }
        Ok(LoadedWallpaper {
            doc,
            assets,
            builtin: false,
        })
    }

    /// A wallpaper id not used by any built-in or user wallpaper, derived from
    /// `base` (e.g. `my-wallpaper`, `my-wallpaper-2`, ...).
    pub fn unique_id(&self, base: &str) -> String {
        let base = sanitize_id(base);
        if !self.exists(&base) && base != STARTER_TEMPLATE_ID {
            return base;
        }
        for n in 2..10_000u32 {
            let suffix = format!("-{n}");
            let keep = 64usize.saturating_sub(suffix.len());
            let stem = base[..base.len().min(keep)].trim_end_matches(['-', '_']);
            let stem = if stem.is_empty() { "wallpaper" } else { stem };
            let candidate = format!("{stem}{suffix}");
            if !self.exists(&candidate) {
                return candidate;
            }
        }
        let suffix = format!("-{}", sonora_now_ms());
        let keep = 64usize.saturating_sub(suffix.len());
        format!("{}{suffix}", &base[..base.len().min(keep)])
    }

    /// Validate and store a user wallpaper. Built-in ids are reserved: the
    /// Studio duplicates a built-in under a fresh id before editing.
    pub fn save_user_doc(
        &self,
        doc: &WallpaperDoc,
        assets: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), String> {
        if is_builtin_id(&doc.id) {
            return Err(format!("`{}` is a built-in wallpaper id and cannot be overwritten", doc.id));
        }
        if !is_valid_id(&doc.id) {
            return Err("Wallpaper id must use lowercase letters, digits, hyphen or underscore (2–64 characters).".into());
        }
        validate_document(doc).map_err(|e| e.to_string())?;
        let needed = referenced_assets(doc);
        for name in &needed {
            if !safe_asset_rel(name) || !is_image_asset(name) {
                return Err(format!("Image asset `{name}` must be a relative .png/.jpg path."));
            }
            if !assets.contains_key(name) {
                return Err(format!("Wallpaper needs the image asset `{name}`."));
            }
        }

        let dir = self.user_dir(&doc.id);
        let assets_dir = dir.join("assets");
        fs::create_dir_all(&assets_dir).map_err(|e| format!("cannot create wallpaper folder: {e}"))?;
        // Remove assets that are no longer referenced, then write current ones.
        if let Ok(existing) = fs::read_dir(&assets_dir) {
            for entry in existing.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let _ = fs::remove_file(path);
                }
            }
        }
        for name in &needed {
            let bytes = &assets[name];
            if bytes.len() > sonora_core::model::MAX_ASSET_BYTES {
                return Err(format!("Image asset `{name}` is larger than the 16 MB limit."));
            }
            let target = assets_dir.join(name);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("cannot create asset folder: {e}"))?;
            }
            fs::write(&target, bytes).map_err(|e| format!("cannot store asset `{name}`: {e}"))?;
        }
        let json = serde_json::to_vec_pretty(doc).map_err(|e| format!("cannot encode wallpaper: {e}"))?;
        atomic_write(&self.user_manifest_path(&doc.id), &json)?;
        Ok(())
    }

    /// Delete a user wallpaper (built-ins cannot be deleted).
    pub fn delete_user_doc(&self, id: &str) -> Result<(), String> {
        if is_builtin_id(id) {
            return Err("Built-in wallpapers cannot be deleted.".into());
        }
        if !is_valid_id(id) {
            return Err(format!("invalid wallpaper id `{id}`"));
        }
        let dir = self.user_dir(id);
        if dir.is_dir() {
            fs::remove_dir_all(&dir).map_err(|e| format!("cannot delete wallpaper `{id}`: {e}"))?;
        }
        let _ = fs::remove_file(self.thumbnail_path(id));
        Ok(())
    }

    /// Rename a user wallpaper's display name (id and folder stay the same).
    pub fn rename_user_doc(&self, id: &str, name: &str) -> Result<(), String> {
        let mut loaded = self.load(id)?;
        if loaded.builtin {
            return Err("Built-in wallpapers cannot be renamed.".into());
        }
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err("Wallpaper name must be 1–60 characters.".into());
        }
        loaded.doc.name = name.to_string();
        self.save_user_doc(&loaded.doc, &loaded.assets)
    }

    /// Import a `.sonora` package. If its id collides with an existing
    /// wallpaper, the import gets a fresh id so nothing is overwritten.
    pub fn import_package(&self, bytes: &[u8]) -> Result<WallpaperDoc, String> {
        let unpacked = unpack_package(bytes).map_err(|e| e.to_string())?;
        let mut doc = unpacked.doc;
        if self.exists(&doc.id) || doc.id == STARTER_TEMPLATE_ID {
            doc.id = self.unique_id(&doc.id);
        }
        self.save_user_doc(&doc, &unpacked.assets)?;
        Ok(doc)
    }

    /// Pack a wallpaper as a `.sonora` package for sharing.
    pub fn export_package(&self, id: &str) -> Result<Vec<u8>, String> {
        let loaded = self.load(id)?;
        pack_document(&loaded.doc, &loaded.assets).map_err(|e| e.to_string())
    }

    // ---- Settings --------------------------------------------------------

    pub fn load_settings(&self) -> sonora_core::Settings {
        match fs::read_to_string(self.settings_path()) {
            Ok(text) => match serde_json::from_str::<sonora_core::Settings>(&text) {
                Ok(s) => s.normalized(),
                Err(_) => sonora_core::Settings::default(),
            },
            Err(_) => sonora_core::Settings::default(),
        }
    }

    pub fn save_settings(&self, settings: &sonora_core::Settings) -> Result<(), String> {
        let settings = settings.clone().normalized();
        let json = serde_json::to_vec_pretty(&settings).map_err(|e| format!("cannot encode settings: {e}"))?;
        atomic_write(&self.settings_path(), &json)
    }

    /// Last-modified time of settings.json, used by the worker to detect
    /// edits made by the Studio or by hand.
    pub fn settings_stamp(&self) -> Option<SystemTime> {
        fs::metadata(self.settings_path()).and_then(|m| m.modified()).ok()
    }

    // ---- Thumbnails ------------------------------------------------------

    pub fn thumbnail_path(&self, id: &str) -> PathBuf {
        let name = if is_valid_id(id) { id.to_string() } else { sanitize_id(id) };
        self.thumbnails_dir().join(format!("{name}.jpg"))
    }

    pub fn save_thumbnail(&self, id: &str, jpeg: &[u8]) -> Result<(), String> {
        atomic_write(&self.thumbnail_path(id), jpeg)
    }

    pub fn load_thumbnail(&self, id: &str) -> Option<Vec<u8>> {
        fs::read(self.thumbnail_path(id)).ok()
    }

    pub fn clear_thumbnail(&self, id: &str) {
        let _ = fs::remove_file(self.thumbnail_path(id));
    }

    // ---- Convenience for the worker --------------------------------------

    /// Load a wallpaper with per-wallpaper parameter overrides applied. Falls
    /// back to the default built-in if `id` is missing or damaged.
    pub fn load_for_display(
        &self,
        id: &str,
        overrides: Option<&ParamMap>,
    ) -> Result<(LoadedWallpaper, ParamMap), String> {
        let loaded = match self.load(id) {
            Ok(l) => l,
            Err(first) => {
                if id != DEFAULT_WALLPAPER_ID {
                    self.load(DEFAULT_WALLPAPER_ID).map_err(|e| format!("{first}; fallback failed: {e}"))?
                } else {
                    return Err(first);
                }
            }
        };
        let params = loaded
            .doc
            .resolve_params(overrides.unwrap_or(&ParamMap::new()));
        Ok((loaded, params))
    }

    /// Ensure the settings file exists on first run.
    pub fn ensure_settings_file(&self) -> Result<(), String> {
        if !self.settings_path().is_file() {
            self.save_settings(&sonora_core::Settings::default())?;
        }
        Ok(())
    }
}

/// Milliseconds since the Unix epoch.
pub fn sonora_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Append a line to the worker log (best effort, also prints when
/// `SONORA_LOG=1`).
pub fn log_line(dir: &Path, message: &str) {
    let line = format!("[{}] {}\n", sonora_now_ms(), message);
    let logs = dir.join("logs");
    let _ = fs::create_dir_all(&logs);
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs.join("worker.log"))
    {
        let _ = file.write_all(line.as_bytes());
    }
    if std::env::var_os("SONORA_LOG").is_some() {
        eprint!("{line}");
    }
}

/// Paint the tiny "no preview" placeholder used when a thumbnail is missing:
/// a dark vertical gradient. Returns JPEG bytes.
pub fn placeholder_thumbnail() -> Vec<u8> {
    use image::ImageEncoder;
    let w = 32u32;
    let h = 18u32;
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        let t = y as f32 / (h - 1) as f32;
        let r = (14.0 + 12.0 * t) as u8;
        let g = (13.0 + 10.0 * t) as u8;
        let b = (22.0 + 18.0 * t) as u8;
        for _ in 0..w {
            rgb.extend_from_slice(&[r, g, b]);
        }
    }
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 70);
    let _ = enc.write_image(&rgb, w, h, image::ExtendedColorType::Rgb8);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonora_core::{ParamValue, Settings};
    use sonora_wallpapers;

    fn temp_lib(name: &str) -> (Library, PathBuf) {
        let dir = std::env::temp_dir().join(format!("sonora-lib-test-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let lib = Library::new(&dir).expect("library");
        (lib, dir)
    }

    #[test]
    fn lists_builtins_and_saves_user_wallpapers() {
        let (lib, dir) = temp_lib("list");
        let listed = lib.list();
        assert_eq!(listed.len(), 5);
        assert!(listed.iter().all(|s| s.builtin));
        assert!(listed.iter().any(|s| s.id == "bass-bloom"));

        let mut doc = sonora_wallpapers::bass_bloom();
        doc.id = "my-bloom".into();
        doc.name = "My Bloom".into();
        doc.author = "Tester".into();
        lib.save_user_doc(&doc, &BTreeMap::new()).expect("save");
        let listed = lib.list();
        assert_eq!(listed.len(), 6);
        let mine = listed.iter().find(|s| s.id == "my-bloom").expect("user doc listed");
        assert!(!mine.builtin);
        assert!(mine.audio_reactive);

        let loaded = lib.load("my-bloom").expect("load");
        assert_eq!(loaded.doc.name, "My Bloom");
        assert!(!loaded.builtin);

        lib.delete_user_doc("my-bloom").expect("delete");
        assert!(lib.load("my-bloom").is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_builtin_overwrite_and_bad_ids() {
        let (lib, dir) = temp_lib("reject");
        let doc = sonora_wallpapers::bass_bloom();
        let err = lib.save_user_doc(&doc, &BTreeMap::new()).unwrap_err();
        assert!(err.contains("built-in"), "{err}");

        let mut bad = sonora_wallpapers::bass_bloom();
        bad.id = "../evil".into();
        assert!(lib.save_user_doc(&bad, &BTreeMap::new()).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn package_export_and_import_round_trip_with_collision_rename() {
        let (lib, dir) = temp_lib("pkg");
        let bytes = lib.export_package("neon-lattice").expect("export builtin");
        let imported = lib.import_package(&bytes).expect("import");
        assert_eq!(imported.id, "neon-lattice-2");
        assert!(lib.exists("neon-lattice-2"));
        let again = lib.import_package(&bytes).expect("import again");
        assert_eq!(again.id, "neon-lattice-3");

        let out = lib.export_package("neon-lattice-2").expect("export user");
        let unpacked = unpack_package(&out).expect("repack parses");
        assert_eq!(unpacked.doc.id, "neon-lattice-2");
        assert_eq!(unpacked.doc.name, "Neon Lattice");

        // Import collision keeps a fresh id but does not overwrite.
        let loaded = lib.load("neon-lattice-2").unwrap();
        assert_eq!(loaded.doc.id, "neon-lattice-2");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unique_ids_and_thumbnail_cache_work() {
        let (lib, dir) = temp_lib("misc");
        assert_eq!(lib.unique_id("bass-bloom"), "bass-bloom-2");
        assert_eq!(lib.unique_id("Fresh Idea!"), "fresh-idea");
        assert_eq!(lib.unique_id("reactive-starter"), "reactive-starter-2");

        assert!(lib.load_thumbnail("bass-bloom").is_none());
        lib.save_thumbnail("bass-bloom", &placeholder_thumbnail()).unwrap();
        assert!(lib.load_thumbnail("bass-bloom").is_some());
        lib.clear_thumbnail("bass-bloom");
        assert!(lib.load_thumbnail("bass-bloom").is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_round_trip_and_overrides_normalise() {
        let (lib, dir) = temp_lib("settings");
        lib.ensure_settings_file().unwrap();
        let mut settings = Settings {
            active_wallpaper: "aether-dust".into(),
            ..Settings::default()
        };
        settings.assignments.insert("DISPLAY2".into(), "lumen-ripple".into());
        settings.audio.sensitivity = 99.0;
        settings.audio.smoothing = -4.0;
        let mut ov = ParamMap::new();
        ov.insert("intensity".into(), ParamValue::Number(1.4));
        settings.overrides.insert("aether-dust".into(), ov);
        lib.save_settings(&settings).unwrap();

        let loaded = lib.load_settings();
        assert_eq!(loaded.active_wallpaper, "aether-dust");
        assert_eq!(loaded.wallpaper_for("DISPLAY2"), "lumen-ripple");
        assert_eq!(loaded.wallpaper_for("DISPLAY1"), "aether-dust");
        assert_eq!(loaded.audio.sensitivity, 4.0);
        assert_eq!(loaded.audio.smoothing, 0.0);

        let (loaded_wall, params) = lib
            .load_for_display("aether-dust", loaded.overrides.get("aether-dust"))
            .unwrap();
        assert!(loaded_wall.builtin);
        assert_eq!(params.get("intensity").and_then(|v| v.as_f32()), Some(1.4));
        let (fallback, _) = lib.load_for_display("does-not-exist", None).unwrap();
        assert_eq!(fallback.doc.id, DEFAULT_WALLPAPER_ID);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn starter_template_loads_and_sanitizes_ids() {
        let loaded = Library::new(std::env::temp_dir().join("sonora-unused")).unwrap();
        let starter = loaded.load(STARTER_TEMPLATE_ID).expect("starter");
        assert_eq!(starter.doc.id, STARTER_TEMPLATE_ID);
        assert_eq!(sanitize_id("!!"), "wallpaper");
        assert_eq!(sanitize_id("123 abc"), "w-123-abc");
        assert_eq!(sanitize_id("My Cool Wallpaper"), "my-cool-wallpaper");
    }

    #[test]
    fn rejects_traversal_ids_and_keeps_long_collision_ids_valid() {
        let (lib, dir) = temp_lib("ids");
        // A crafted id must not escape the library even if a folder matches.
        let outside = dir.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(
            outside.join("wallpaper.json"),
            serde_json::to_string(&sonora_wallpapers::bass_bloom()).unwrap(),
        )
        .unwrap();
        assert!(!lib.is_user_wallpaper("../outside"));
        assert!(lib.load("../outside").is_err());
        assert!(lib.delete_user_doc("../outside").is_err());
        assert!(outside.join("wallpaper.json").is_file());

        // Long display names keep the collision suffix inside the 64 char limit.
        let long = format!("{}-{}", "a".repeat(55), "b".repeat(20));
        let first = lib.unique_id(&long);
        assert!(is_valid_id(&first), "{first}");
        assert_eq!(first.len(), 64);
        let mut doc = sonora_wallpapers::bass_bloom();
        doc.id = first.clone();
        lib.save_user_doc(&doc, &BTreeMap::new()).expect("save long id");
        let second = lib.unique_id(&long);
        assert!(is_valid_id(&second), "{second}");
        assert!(second.ends_with("-2"), "{second}");
        assert_ne!(second, first);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn image_assets_round_trip_through_load() {
        let (lib, dir) = temp_lib("assets");
        let mut doc = sonora_wallpapers::bass_bloom();
        doc.id = "image-test".into();
        doc.layers.push(sonora_core::Layer {
            id: "photo".into(),
            name: "Photo".into(),
            visible: true,
            blend: sonora_core::BlendMode::Alpha,
            transform: sonora_core::Transform::default(),
            palette: ["#000000".into(), "#ffffff".into(), "#ff0000".into(), "#00ff00".into()],
            kind: LayerKind::Image { asset: "photo.png".into() },
        });
        let mut assets = BTreeMap::new();
        assets.insert("photo.png".to_string(), vec![1u8, 2, 3, 4, 5]);
        lib.save_user_doc(&doc, &assets).expect("save with asset");
        let loaded = lib.load("image-test").expect("load");
        assert_eq!(
            loaded.assets.get("photo.png").map(Vec::as_slice),
            Some(&[1u8, 2, 3, 4, 5][..])
        );
        let _ = fs::remove_dir_all(dir);
    }
}
