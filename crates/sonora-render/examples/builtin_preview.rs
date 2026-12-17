//! Render every built-in wallpaper offscreen to JPEG files for visual checks.
//!
//! Usage: cargo run -p sonora-render --example builtin_preview -- <out_dir> [time] [demo|silent]

use std::collections::BTreeMap;

use sonora_core::AudioFrame;
use sonora_render::{encode_jpeg, render_thumbnail, Renderer};
use sonora_wallpapers::builtins;

fn main() {
    let out_dir = std::env::args().nth(1).unwrap_or_else(|| "target/builtin-previews".into());
    let time: f32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(0.05);
    let mode = std::env::args().nth(3).unwrap_or_else(|| "demo".into());
    std::fs::create_dir_all(&out_dir).expect("create output dir");

    let audio = if mode == "silent" {
        AudioFrame::silent()
    } else {
        AudioFrame::demo_at(time)
    };
    let width: u32 = std::env::args().nth(4).and_then(|s| s.parse().ok()).unwrap_or(960);
    let height: u32 = std::env::args().nth(5).and_then(|s| s.parse().ok()).unwrap_or(540);

    let mut renderer = Renderer::new_headless().expect("headless GPU");
    println!("GPU: {} ({}, {})", renderer.gpu.info.name, renderer.gpu.info.backend, renderer.gpu.info.adapter_type);

    for doc in builtins() {
        let params = doc.default_params();
        let start = std::time::Instant::now();
        let rb = match render_thumbnail(&mut renderer, &doc, &params, &BTreeMap::new(), width, height, &audio, time.max(0.04)) {
            Ok(rb) => rb,
            Err(e) => {
                eprintln!("{}: render failed: {e}", doc.id);
                std::process::exit(1);
            }
        };
        let elapsed = start.elapsed();
        let jpg = encode_jpeg(&rb, 88).expect("encode jpeg");
        let path = format!("{out_dir}/{}-{mode}.jpg", doc.id);
        std::fs::write(&path, &jpg).expect("write jpeg");
        let total: f64 = rb
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| (p[0] as f64 + p[1] as f64 + p[2] as f64) / 3.0)
            .sum();
        let mean = total / (rb.width * rb.height) as f64;
        println!("{path}: {}x{}, {} KB, mean luma {:.1}, {:?}", rb.width, rb.height, jpg.len() / 1024, mean, elapsed);
    }
    println!("pipelines cached: {}", renderer.cached_pipeline_count());
}
