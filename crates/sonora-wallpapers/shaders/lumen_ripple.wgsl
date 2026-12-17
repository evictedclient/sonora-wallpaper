// Lumen Ripple — silk-like caustic light with ripples born from every beat.
// Bass broadens the light bands, mids bend the flow, treble adds fine
// caustic filaments and the beat sends concentric ripples across the pool.

fn hue_rotate(c: vec3<f32>, turns: f32) -> vec3<f32> {
    let k = vec3<f32>(0.57735027, 0.57735027, 0.57735027);
    let ang = turns * 6.2831853;
    let cs = cos(ang);
    let sn = sin(ang);
    return c * cs + cross(k, c) * sn + k * dot(k, c) * (1.0 - cs);
}

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let suv = sonora_scene_uv(uv);
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let p = (suv - vec2<f32>(0.5, 0.5)) * vec2<f32>(aspect, 1.0);
    let r = length(p);
    let t = u.time.x * (0.30 + 0.62 * u.controls.y);

    let bass = clamp(u.audio_a.y, 0.0, 1.3);
    let mid = clamp(u.audio_a.z, 0.0, 1.3);
    let treble = clamp(u.audio_a.w, 0.0, 1.3);
    let beat_phase = u.audio_b.y;
    let pulse = clamp(u.controls.z, 0.0, 2.0);
    let energy = clamp(u.controls.w, 0.0, 2.0);
    let intensity = clamp(u.controls.x, 0.0, 2.5);
    let glow = clamp(u.extra.y, 0.0, 2.5);
    let warp = clamp(u.extra.z, 0.0, 2.0);

    let mask = 1.0 - smoothstep(0.20, 1.25, r);
    var col = u.palette0.rgb * (0.50 + 0.42 * (1.0 - smoothstep(0.0, 1.25, r)));

    // Two-level domain warped flow field.
    let flow = vec2<f32>(
        sonora_fbm(p * 1.6 + vec2<f32>(t * 0.10, 0.0)),
        sonora_fbm(p * 1.6 + vec2<f32>(4.7, -t * 0.09))
    ) - vec2<f32>(0.5, 0.5);
    let q = p + flow * (0.55 + 0.35 * warp) + vec2<f32>(0.0, 0.06 * sin(t * 0.6));
    let n = sonora_fbm(q * 2.2 + vec2<f32>(t * 0.05, 0.0));

    // Broad silky ridges and fine secondary folds.
    let ridge_phase = n * 7.0 + q.x * 2.4 + q.y * 1.6 - t * 0.35;
    let ridge = pow(1.0 - abs(sin(ridge_phase)), 7.0);
    let ridge2 = pow(1.0 - abs(sin(n * 13.0 - q.x * 5.2 + q.y * 3.4 + t * 0.22)), 14.0);
    let c1 = mix(u.palette1.rgb, u.palette2.rgb,
        smoothstep(0.25, 0.82, n + 0.22 * sin(t * 0.2)));
    let c2 = mix(u.palette2.rgb, u.palette3.rgb, smoothstep(0.20, 0.90, 1.0 - n));
    col = col + c1 * ridge * mask
        * (0.16 + 0.52 * bass + 0.36 * mid + 0.25 * pulse) * (0.45 + 0.65 * intensity);
    col = col + c2 * ridge2 * mask
        * (0.10 + 0.55 * treble + 0.30 * energy + 0.20 * pulse) * (0.45 + 0.65 * intensity);

    // A luminous stream crossing the pool diagonally.
    let stream_d = (p.x * 0.75 + p.y * 0.55) - 0.10 * sin(t * 0.4) - flow.x * 0.55;
    let stream = exp(-abs(stream_d) * 7.0);
    col = col + mix(u.palette1.rgb, u.palette3.rgb, 0.35) * stream
        * (0.10 + 0.30 * bass + 0.18 * intensity) * (0.45 + 0.55 * mask) * (0.6 + 0.4 * glow);

    // Concentric ripples from a slowly orbiting source.
    let cp = p - vec2<f32>(0.20 * sin(t * 0.23), 0.11 * cos(t * 0.19));
    let cr = length(cp);
    let ripple_phase = cr * (24.0 - 6.0 * bass) - t * 2.0 - bass * 7.0;
    let ripple = pow(0.5 + 0.5 * sin(ripple_phase), 5.0) * exp(-cr * 1.9);
    col = col + mix(u.palette2.rgb, u.palette3.rgb, 0.6) * ripple
        * (0.22 + 0.85 * pulse + 0.48 * bass) * (0.55 + 0.65 * intensity) * (0.65 + 0.45 * glow);

    // Beat shock ring.
    let shock_r = 0.08 + beat_phase * (0.70 + 0.25 * bass);
    let ring = exp(-abs(cr - shock_r) * 34.0) * (1.0 - beat_phase)
        * (0.25 + 0.95 * pulse + 0.35 * bass);
    col = col + u.palette3.rgb * ring * 0.62;

    // Caustic filaments sparked by treble.
    let caust = pow(1.0 - abs(sonora_fbm(q * 5.0 + vec2<f32>(-t * 0.12, t * 0.08)) * 2.0 - 1.0), 9.0);
    col = col + mix(u.palette1.rgb, vec3<f32>(1.0, 0.97, 0.90), 0.5) * caust * mask
        * (0.04 + 0.42 * treble * (0.5 + 0.8 * energy)) * (0.6 + 0.5 * glow);

    // Bright heart of the ripple source.
    let heart = exp(-cr * cr * 30.0) * (0.28 + 0.75 * bass + 0.90 * pulse);
    col = col + mix(u.palette3.rgb, vec3<f32>(1.0, 0.96, 0.90), 0.40) * heart * 0.55;

    // A few floating motes catch the treble.
    let sp = suv * vec2<f32>(aspect, 1.0) * 20.0 + flow * 0.8;
    let cell = floor(sp);
    let f = fract(sp) - vec2<f32>(0.5, 0.5);
    let h = sonora_hash(cell + vec2<f32>(4.3, 1.9));
    let tw = pow(max(0.0, sin(t * (1.0 + h * 1.5) + h * 27.0)), 4.0);
    let mote = exp(-dot(f, f) * 60.0) * step(0.80, h) * tw;
    col = col + mix(u.palette3.rgb, vec3<f32>(1.0, 0.98, 0.92), 0.5) * mote
        * (0.35 + 1.4 * treble + 0.3 * energy);

    col = hue_rotate(col, u.extra.x);
    return sonora_finish(col);
}
