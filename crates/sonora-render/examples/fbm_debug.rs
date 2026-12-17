//! Debug helper: render raw noise/fbm fields to check for discontinuities.
//! Usage: cargo run -p sonora-render --example fbm_debug -- <out.png> <mode> [scale]

use std::collections::BTreeMap;

use sonora_core::{AudioFrame, BlendMode, Layer, LayerKind, ParamMap, PostFx, Transform, WallpaperDoc};
use sonora_render::{encode_png, render_thumbnail, Renderer};

const PREAMBLE: &str = r#"
fn hue_rotate(c: vec3<f32>, turns: f32) -> vec3<f32> { return c; }
"#;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "target/preview/fbm.png".into());
    let mode = std::env::args().nth(2).unwrap_or_else(|| "fbm".into());
    let scale: f32 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(2.2);
    let body = match mode.as_str() {
        "noise" => format!("let n = sonora_noise(p * {scale});"),
        "hash" => format!("let n = fract(sonora_hash(floor(p * {scale}) * 0.01));"),
        "ridge" => format!("let n = pow(1.0 - abs(sin(sonora_fbm(p * {scale}) * 7.0)), 7.0);"),
        "noiseoff" => format!("let n = sonora_noise(p * {scale} + vec2<f32>(17.1, 9.2));"),
        "noiseoff2" => format!("let n = sonora_noise(p * {scale} + vec2<f32>(44.7, 27.9));"),
        "fbm_nooff" => format!("var q = p * {scale}; var s = 0.0; var amp = 0.5; for (var i = 0; i < 4; i = i + 1) {{ s = s + amp * sonora_noise(q); q = q * 2.03; amp = amp * 0.5; }} let n = s;"),
        "fbm_unroll" => format!("let q0 = p * {scale}; let q1 = q0 * 2.03 + vec2<f32>(17.1, 9.2); let q2 = q1 * 2.03 + vec2<f32>(17.1, 9.2); let q3 = q2 * 2.03 + vec2<f32>(17.1, 9.2); let n = 0.5 * sonora_noise(q0) + 0.25 * sonora_noise(q1) + 0.125 * sonora_noise(q2) + 0.0625 * sonora_noise(q3);"),
        _ => format!("let n = sonora_fbm(p * {scale});"),
    };
    let src = format!(
        "{PREAMBLE}\n@fragment\nfn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {{\n let suv = sonora_scene_uv(uv);\n let aspect = u.resolution.x / max(u.resolution.y, 1.0);\n let p = (suv - vec2<f32>(0.5, 0.5)) * vec2<f32>(aspect, 1.0);\n {body}\n return sonora_finish(vec3<f32>(n, n, n));\n}}\n"
    );
    let doc = WallpaperDoc {
        format: sonora_core::PACKAGE_FORMAT.into(),
        format_version: 1,
        id: "debug".into(),
        name: "Debug".into(),
        version: "1.0.0".into(),
        author: String::new(),
        description: String::new(),
        tags: vec![],
        accent: "#ff7a59".into(),
        parameters: vec![],
        graph: Default::default(),
        layers: vec![Layer {
            id: "fx".into(),
            name: "fx".into(),
            visible: true,
            blend: BlendMode::Alpha,
            transform: Transform::default(),
            palette: ["#000000".into(), "#ffffff".into(), "#ffffff".into(), "#ffffff".into()],
            kind: LayerKind::Shader { source: src },
        }],
        post: PostFx { bloom: 0.0, vignette: 0.0, grain: 0.0, chromatic: 0.0, ..PostFx::default() },
        timeline: Default::default(),
    };
    let mut renderer = Renderer::new_headless().expect("GPU");
    let rb = render_thumbnail(&mut renderer, &doc, &ParamMap::new(), &BTreeMap::new(), 960, 540, &AudioFrame::silent(), 0.0).expect("render");
    std::fs::write(&out, encode_png(&rb).unwrap()).expect("write");
    println!("wrote {out}");
}
