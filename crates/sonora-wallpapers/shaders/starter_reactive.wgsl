// Sonora reactive starter shader.
// Required entry point: @fragment fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32>
//
// Available uniforms (see the Wallpaper SDK docs):
//   u.time.x                  scene time in seconds
//   u.audio_a                 level, bass, mid, treble
//   u.audio_b                 beat, beat_phase, bass_pulse, energy
//   u.controls                intensity, speed, pulse, energy   (driven by your node graph)
//   u.extra                   hue, glow, warp, reveal           (driven by your node graph)
//   u.palette0..3             background, primary, secondary, accent (linear RGB)
//   sonora_band(i)            32 log-spaced spectrum bands, 0..1
//   sonora_scene_uv(uv)       applies the layer transform

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let p = (sonora_scene_uv(uv) - vec2<f32>(0.5, 0.5))
        * vec2<f32>(u.resolution.x / max(u.resolution.y, 1.0), 1.0);
    let r = length(p);
    let t = u.time.x * (0.4 + 0.6 * u.controls.y);

    let bass = u.audio_a.y;
    let beat = u.audio_b.x;
    let pulse = clamp(u.controls.z, 0.0, 2.0);
    let intensity = clamp(u.controls.x, 0.0, 2.5);
    let glow = clamp(u.extra.y, 0.0, 2.0);

    // Rings bend with bass and travel with time.
    let rings = pow(0.5 + 0.5 * sin(r * 34.0 - t * 2.0 - bass * 8.0), 3.5);
    let bands = 0.35 + 0.65 * sonora_band(i32(clamp(r * 9.0, 0.0, 31.0)));

    var col = u.palette0.rgb * (0.55 + 0.45 * (1.0 - smoothstep(0.0, 1.2, r)));
    col = col + u.palette1.rgb * rings * bands * (0.25 + 0.75 * bass + 0.35 * beat)
        * (0.45 + 0.55 * intensity) * (0.6 + 0.6 * glow);
    col = col + u.palette2.rgb * exp(-r * 4.0)
        * (0.18 + 0.45 * u.controls.w + 0.65 * pulse) * (0.5 + 0.5 * intensity);
    col = col + u.palette3.rgb * exp(-r * r * 26.0) * (0.25 + 1.30 * pulse + 0.45 * bass);

    return sonora_finish(col);
}
