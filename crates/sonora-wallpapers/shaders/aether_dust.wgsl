// Aether Dust — nebula backdrop for the Stardust particle layer.
// Bass swells the gas, mids twist the spiral filaments, the beat drives a
// shock ring and sends the particle layer outward through the graph.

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
    let ang = atan2(p.y, p.x);
    let t = u.time.x * (0.30 + 0.65 * u.controls.y);

    let bass = clamp(u.audio_a.y, 0.0, 1.3);
    let treble = clamp(u.audio_a.w, 0.0, 1.3);
    let beat_phase = u.audio_b.y;
    let pulse = clamp(u.controls.z, 0.0, 2.0);
    let energy = clamp(u.controls.w, 0.0, 2.0);
    let intensity = clamp(u.controls.x, 0.0, 2.5);
    let glow = clamp(u.extra.y, 0.0, 2.5);
    let warp = clamp(u.extra.z, 0.0, 2.0);

    // Twisted polar field gives the nebula its spiral arms.
    let twist = t * 0.05 + (1.0 - smoothstep(0.0, 1.2, r)) * 1.55;
    let sa = ang + twist;
    let sp = vec2<f32>(cos(sa), sin(sa)) * (r + 0.05 * bass);

    let n1 = sonora_fbm(sp * 2.15 + vec2<f32>(t * 0.07, 1.3));
    let n2 = sonora_fbm(sp * 3.9 + vec2<f32>(-t * 0.05, 4.2) + n1 * (0.9 + 0.6 * warp));
    let dens = smoothstep(0.30, 0.86, n1 * 0.82 + n2 * 0.42);
    let edge = 1.0 - smoothstep(0.15, 1.5, r);

    var col = u.palette0.rgb * (0.46 + 0.54 * (1.0 - smoothstep(0.0, 1.3, r)));
    let neb_col = mix(u.palette2.rgb, u.palette1.rgb, smoothstep(0.15, 0.82, n2))
        + u.palette3.rgb * pow(n1, 3.0) * 0.55;
    col = col + neb_col * dens * (0.10 + 0.22 * bass + 0.12 * energy)
        * (0.45 + 0.55 * intensity) * edge;

    // Luminous spiral filaments.
    let spiral = 0.5 + 0.5 * sin(sa * 3.0 - r * 10.5 + t * 0.75 + n1 * 5.2);
    let ribbon = pow(spiral, 7.0) * exp(-r * 1.9);
    let rib_col = mix(u.palette1.rgb, u.palette2.rgb, 0.5 + 0.5 * sin(sa * 2.0 + t * 0.25));
    col = col + rib_col * ribbon * (0.10 + 0.42 * bass + 0.35 * pulse)
        * (0.5 + 0.6 * glow) * (0.5 + 0.5 * intensity);

    // Soft luminous heart, brighter with bass.
    let core = exp(-r * r * 22.0) * (0.32 + 0.85 * bass + 0.9 * pulse);
    col = col + mix(u.palette1.rgb, vec3<f32>(1.0, 0.94, 0.90), 0.40) * core * 0.62;

    // Beat shock ring.
    let shock_r = 0.10 + beat_phase * (0.62 + 0.25 * bass);
    let ring = exp(-abs(r - shock_r) * 30.0) * (1.0 - beat_phase)
        * (0.20 + 0.85 * pulse + 0.35 * bass);
    col = col + mix(u.palette2.rgb, u.palette3.rgb, 0.5) * ring * 0.62;

    // Faint background stars; the particle layer adds the foreground dust.
    let cell = floor(suv * vec2<f32>(aspect, 1.0) * 52.0);
    let f = fract(suv * vec2<f32>(aspect, 1.0) * 52.0) - vec2<f32>(0.5, 0.5);
    let h = sonora_hash(cell + vec2<f32>(1.7, 8.3));
    let tw = pow(max(0.0, sin(t * (0.9 + h * 1.8) + h * 33.0)), 5.0);
    let star = exp(-dot(f, f) * 50.0) * step(0.80, h) * tw;
    col = col + mix(u.palette3.rgb, vec3<f32>(1.0, 0.96, 0.9), 0.4) * star
        * (0.35 + 1.5 * treble + 0.4 * energy);

    col = hue_rotate(col, u.extra.x);
    return sonora_finish(col);
}
