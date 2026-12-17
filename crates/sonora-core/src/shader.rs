use std::collections::BTreeMap;

use crate::model::ParamMap;
use crate::model::ParamValue;

/// WGSL prelude shared by the renderer and the offline validator.
/// User shader layers only write `@fragment fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32>`.
pub const SHADER_PRELUDE: &str = r#"// Sonora layer shader prelude (generated -- do not edit).
struct SonoraUniforms {
    resolution: vec4<f32>,
    time: vec4<f32>,
    audio_a: vec4<f32>,
    audio_b: vec4<f32>,
    audio_c: vec4<f32>,
    controls: vec4<f32>,
    extra: vec4<f32>,
    transform: vec4<f32>,
    palette0: vec4<f32>,
    palette1: vec4<f32>,
    palette2: vec4<f32>,
    palette3: vec4<f32>,
    bands: array<vec4<f32>, 8>,
};

@group(0) @binding(0) var<uniform> u: SonoraUniforms;
@group(0) @binding(1) var sonora_tex: texture_2d<f32>;
@group(0) @binding(2) var sonora_samp: sampler;

struct SonoraVarying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> SonoraVarying {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = positions[vi];
    var out: SonoraVarying;
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn sonora_palette(i: i32) -> vec3<f32> {
    let k = i & 3;
    if (k == 0) { return u.palette0.rgb; }
    if (k == 1) { return u.palette1.rgb; }
    if (k == 2) { return u.palette2.rgb; }
    return u.palette3.rgb;
}

fn sonora_band(i: i32) -> f32 {
    let k = clamp(i, 0, 31);
    return u.bands[k / 4][k % 4];
}

// Applies the layer transform (position, scale, rotation) around the centre.
fn sonora_scene_uv(uv: vec2<f32>) -> vec2<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let centre = vec2<f32>(0.5, 0.5) + vec2<f32>(u.transform.x, u.transform.y);
    var p = (uv - centre) * vec2<f32>(aspect, 1.0);
    let ang = -u.transform.w;
    let cs = cos(ang);
    let sn = sin(ang);
    p = vec2<f32>(p.x * cs - p.y * sn, p.x * sn + p.y * cs);
    p = p / max(u.transform.z, 0.001);
    return p / vec2<f32>(aspect, 1.0) + vec2<f32>(0.5, 0.5);
}

fn sonora_hash(p: vec2<f32>) -> f32 {
    // Hoskins-style hash: stable on GPUs at large integer coordinates.
    var q = fract(vec3<f32>(p.x, p.y, p.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q = q + vec3<f32>(dot(q, q.yzx + vec3<f32>(33.33)));
    return fract((q.x + q.y) * q.z);
}

fn sonora_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = sonora_hash(i);
    let b = sonora_hash(i + vec2<f32>(1.0, 0.0));
    let c = sonora_hash(i + vec2<f32>(0.0, 1.0));
    let d = sonora_hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}

fn sonora_fbm(p: vec2<f32>) -> f32 {
    var q = p;
    var amp = 0.5;
    var sum = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        sum = sum + amp * sonora_noise(q);
        q = q * 2.03 + vec2<f32>(17.1, 9.2);
        amp = amp * 0.5;
    }
    return sum;
}

fn sonora_hsv(h: f32, s: f32, v: f32) -> vec3<f32> {
    let k = vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0);
    let p = abs(fract(vec3<f32>(h) + k) * 6.0 - 3.0);
    return v * mix(vec3<f32>(1.0), clamp(p - 1.0, vec3<f32>(0.0), vec3<f32>(1.0)), s);
}

// Premultiplied, opacity-aware output. Layer shaders return sonora_finish(colour)
// so layer opacity (timeline fades) works with every blend mode.
fn sonora_finish(col: vec3<f32>) -> vec4<f32> {
    let op = clamp(u.time.w, 0.0, 1.0);
    return vec4<f32>(max(col, vec3<f32>(0.0)) * op, op);
}
// End of Sonora prelude.

"#;

pub const IMAGE_LAYER_SHADER: &str = r#"
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    // Cover-fit the source image into the layer quad and sample it through the transform.
    let src_size = vec2<f32>(textureDimensions(sonora_tex, 0));
    let dst_aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let src_aspect = src_size.x / max(src_size.y, 1.0);
    var p = uv - vec2<f32>(0.5) - vec2<f32>(u.transform.x, u.transform.y);
    // Rotate.
    let ang = -u.transform.w;
    let cs = cos(ang);
    let sn = sin(ang);
    p = vec2<f32>(p.x * cs - p.y * sn, p.x * sn + p.y * cs);
    p = p / max(u.transform.z, 0.001);
    // Cover fit.
    var q = p;
    if (dst_aspect > src_aspect) {
        q.y = (p.y - 0.5) * (src_aspect / dst_aspect) + 0.5;
    } else {
        q.x = (p.x - 0.5) * (dst_aspect / src_aspect) + 0.5;
    }
    let inside = step(0.0, q.x) * step(q.x, 1.0) * step(0.0, q.y) * step(q.y, 1.0);
    let tint = textureSample(sonora_tex, sonora_samp, clamp(q, vec2<f32>(0.0), vec2<f32>(1.0)));
    let boost = 1.0 + 0.35 * u.controls.x + 0.25 * u.controls.z;
    let alpha = tint.a * inside * clamp(u.time.w, 0.0, 1.0);
    return vec4<f32>(tint.rgb * boost * alpha, alpha);
}
"#;

pub const MAX_SHADER_ERROR_CHARS: usize = 1800;

/// Validate a shader layer by combining it with the Sonora prelude and
/// running naga's WGSL parser and validator.
pub fn validate_shader(source: &str) -> Result<(), String> {
    if source.trim().is_empty() {
        return Err("Shader source is empty.".to_string());
    }
    if source.len() > crate::model::MAX_SHADER_BYTES {
        return Err(format!(
            "Shader source is {} bytes; the limit is {} bytes.",
            source.len(),
            crate::model::MAX_SHADER_BYTES
        ));
    }
    validate_full_wgsl(&format!("{SHADER_PRELUDE}{source}"))
}

/// Validate a complete WGSL module that already includes the prelude.
pub fn validate_full_wgsl(full_source: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(full_source).map_err(|e| {
        let mut s = format!("WGSL parse error:\n{}", e.emit_to_string(full_source));
        s.truncate(MAX_SHADER_ERROR_CHARS.min(s.len()));
        s
    })?;
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    );
    validator.validate(&module).map_err(|e| {
        let mut s = format!("WGSL validation error:\n{}", e.emit_to_string(full_source));
        s.truncate(MAX_SHADER_ERROR_CHARS.min(s.len()));
        s
    })?;
    let has_fragment = module
        .entry_points
        .iter()
        .any(|ep| ep.name == "fs_main" && ep.stage == naga::ShaderStage::Fragment);
    if !has_fragment {
        return Err(
            "Shader must define `@fragment fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32>`."
                .to_string(),
        );
    }
    Ok(())
}

/// Parse a `#RGB` or `#RRGGBB` colour into normalised sRGB components.
pub fn parse_hex_color(text: &str) -> Option<[f32; 3]> {
    let h = text.trim().strip_prefix('#')?;
    let (r, g, b) = match h.len() {
        3 => {
            let r = u8::from_str_radix(&h[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&h[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&h[2..3].repeat(2), 16).ok()?;
            (r, g, b)
        }
        6 => {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            (r, g, b)
        }
        _ => return None,
    };
    Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
}

/// Normalise `#RGB`/`#RRGGBB` into lowercase `#rrggbb`.
pub fn normalize_hex_color(text: &str) -> Option<String> {
    let [r, g, b] = parse_hex_color(text)?;
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8
    ))
}

/// Convert normalised sRGB to linear RGB for the HDR render pipeline.
pub fn srgb_to_linear(c: [f32; 3]) -> [f32; 3] {
    fn f(v: f32) -> f32 {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    [f(c[0]), f(c[1]), f(c[2])]
}

pub fn hex_to_linear(text: &str) -> [f32; 3] {
    srgb_to_linear(parse_hex_color(text).unwrap_or([0.4, 0.4, 0.45]))
}

/// Resolve a layer colour slot: either `param:<key>` (referring to a colour
/// parameter) or a literal hex colour. Returns linear RGB.
pub fn resolve_color_spec(spec: &str, params: &ParamMap) -> [f32; 3] {
    if let Some(key) = spec.strip_prefix("param:") {
        if let Some(ParamValue::Text(hex)) = params.get(key.trim()) {
            if let Some(linear) = parse_hex_color(hex).map(srgb_to_linear) {
                return linear;
            }
        }
        return hex_to_linear("#7de3d4");
    }
    hex_to_linear(spec)
}

/// True if a palette/colour spec is structurally valid (literal hex or a
/// `param:<key>` reference that exists in `params` as a colour parameter).
pub fn color_spec_exists(spec: &str, color_param_keys: &BTreeMap<String, ()>) -> bool {
    if let Some(key) = spec.strip_prefix("param:") {
        return color_param_keys.contains_key(key.trim());
    }
    parse_hex_color(spec).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prelude_and_image_shader_validate() {
        validate_shader(IMAGE_LAYER_SHADER).expect("image shader must validate");
    }

    #[test]
    fn bad_shader_is_rejected_with_message() {
        let err = validate_shader("@fragment fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> { return nope; }").unwrap_err();
        assert!(err.contains("WGSL") || err.to_lowercase().contains("error"));
    }

    #[test]
    fn missing_entry_point_is_rejected() {
        let err = validate_shader("fn helper() -> f32 { return 1.0; }").unwrap_err();
        assert!(err.contains("fs_main"));
    }

    #[test]
    fn colors_parse_and_linearise() {
        assert_eq!(normalize_hex_color("#ABC").as_deref(), Some("#aabbcc"));
        assert!(normalize_hex_color("ff7a59").is_none());
        let lin = hex_to_linear("#808080");
        assert!(lin[0] > 0.2 && lin[0] < 0.24);
    }
}
