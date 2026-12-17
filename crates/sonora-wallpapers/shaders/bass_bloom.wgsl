// Bass Bloom — a luminous audio-reactive blossom in deep space.
// Bass opens the petals, the beat sends a shock ring through the rings,
// mids weave radial veins and treble lights the star field.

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
    let t = u.time.x * (0.35 + 0.65 * u.controls.y);

    let bass = clamp(u.audio_a.y, 0.0, 1.3);
    let mid = clamp(u.audio_a.z, 0.0, 1.3);
    let treble = clamp(u.audio_a.w, 0.0, 1.3);
    let beat = u.audio_b.x;
    let beat_phase = u.audio_b.y;
    let pulse = clamp(u.controls.z, 0.0, 2.0);
    let energy = clamp(u.controls.w, 0.0, 2.0);
    let intensity = clamp(u.controls.x, 0.0, 2.5);
    let glow = clamp(u.extra.y, 0.0, 2.5);
    let warp = clamp(u.extra.z, 0.0, 2.0);

    // Deep-space backdrop with a slow drifting nebula.
    let drift = vec2<f32>(
        sonora_fbm(p * 1.7 + vec2<f32>(t * 0.10, 3.1)),
        sonora_fbm(p * 1.7 + vec2<f32>(5.2, -t * 0.08))
    ) - vec2<f32>(0.5, 0.5);
    let neb = sonora_fbm(p * 2.4 + drift * (0.8 + warp * 1.2) + vec2<f32>(0.0, t * 0.04));
    let edge_fade = 1.0 - smoothstep(0.08, 1.25, r);
    var col = u.palette0.rgb * (0.45 + 0.55 * edge_fade);
    col = col + mix(u.palette2.rgb, u.palette1.rgb, neb) * pow(neb, 2.2)
        * (0.16 + 0.20 * bass + 0.09 * energy) * edge_fade;

    // Domain-warped floral coordinate field.
    let wob = vec2<f32>(
        sonora_fbm(p * 2.6 + vec2<f32>(t * 0.17, 1.7)),
        sonora_fbm(p * 2.6 + vec2<f32>(4.3, -t * 0.14))
    ) - vec2<f32>(0.5, 0.5);
    let wp = p + wob * (0.10 + 0.16 * warp);
    let wr = length(wp);
    let wa = atan2(wp.y, wp.x);

    // Five nested bloom rings; petals breathe with bass and pulse.
    var bloom = vec3<f32>(0.0);
    for (var ring = 0; ring < 5; ring = ring + 1) {
        let fr = f32(ring);
        let lobes = 5.0 + fr * 2.0 + sin(t * 0.23 + fr * 1.7);
        let spin = t * (0.10 + fr * 0.045) + fr * 0.7;
        let lobe = pow(0.5 + 0.5 * cos(wa * lobes + spin + sin(t * 0.5 + fr) * 0.6), 1.35);
        let radius = 0.105 + fr * 0.072 + bass * (0.035 + fr * 0.022) + pulse * 0.035
            + 0.018 * sin(t * 0.8 + fr * 1.3);
        let petal_r = radius + lobe * (0.040 + 0.062 * bass + 0.035 * pulse) * (1.0 - fr * 0.08);
        let d = abs(wr - petal_r);
        let ribbon = 1.0 - smoothstep(0.004, 0.030, d);
        let halo = exp(-d * 24.0);
        let fill = (1.0 - smoothstep(petal_r - 0.075, petal_r, wr)) * lobe;
        let base_col = mix(u.palette1.rgb, u.palette2.rgb, smoothstep(0.0, 4.0, fr + 1.4 * lobe));
        let tip = pow(lobe, 3.5);
        let ring_col = mix(base_col, u.palette3.rgb, tip * 0.72);
        let lum = (0.75 + 0.55 * sin(t * 0.7 + fr * 2.1))
            * (0.50 + 0.65 * bass + 0.30 * energy + 0.55 * pulse);
        bloom = bloom + ring_col * (ribbon * 1.15 + halo * 0.36 + fill * 0.10) * lum;
    }

    // Delicate radial veins woven by mids.
    let vein = pow(abs(sin(wa * 18.0 + wr * 12.0 + t * 0.35 + wob.x * 5.0)), 24.0);
    bloom = bloom + mix(u.palette2.rgb, u.palette3.rgb, 0.5) * vein * exp(-wr * 4.2)
        * (0.16 + 0.50 * mid + 0.28 * pulse);

    // Bright nucleus and beat shock ring.
    let core = exp(-wr * wr * 34.0) * (0.32 + 0.90 * bass + 0.95 * pulse);
    let core_halo = exp(-wr * 5.0) * (0.20 + 0.45 * bass + 0.25 * pulse);
    bloom = bloom + mix(u.palette3.rgb, vec3<f32>(1.0, 0.96, 0.90), 0.55) * core * 1.15;
    bloom = bloom + u.palette1.rgb * core_halo * 0.55;

    let shock_r = 0.10 + beat_phase * (0.62 + 0.30 * bass);
    let shock = exp(-abs(wr - shock_r) * 38.0) * (1.0 - beat_phase)
        * (0.22 + 1.05 * pulse + 0.35 * bass);
    bloom = bloom + mix(u.palette2.rgb, u.palette3.rgb, 0.5) * shock * 1.15;

    // Treble stars: two parallax layers of twinkling dust.
    var stars = vec3<f32>(0.0);
    for (var layer = 0; layer < 2; layer = layer + 1) {
        let fl = f32(layer);
        let scale = 26.0 + fl * 19.0;
        let sp = (suv + wob * 0.035 * (fl + 1.0)) * vec2<f32>(aspect, 1.0) * scale;
        let cell = floor(sp);
        let f = fract(sp) - vec2<f32>(0.5, 0.5);
        let h = sonora_hash(cell + vec2<f32>(fl * 17.3, 3.7));
        let tw = pow(max(0.0, sin(t * (1.2 + h * 2.0) + h * 37.0)), 6.0);
        let star = exp(-dot(f, f) * (50.0 - fl * 14.0)) * step(0.72, h) * tw;
        stars = stars + mix(u.palette2.rgb, vec3<f32>(1.0, 0.95, 0.85), 0.5) * star
            * (0.30 + 1.6 * treble + 0.4 * energy);
    }
    // A few crisp hero stars.
    let hero_grid = suv * vec2<f32>(aspect, 1.0) * 9.0;
    let hc = floor(hero_grid);
    let hf = fract(hero_grid) - vec2<f32>(0.5, 0.5);
    let hh = sonora_hash(hc + vec2<f32>(9.1, 2.3));
    let twinkle = 0.45 + 0.55 * sin(t * 1.3 + hh * 20.0);
    let hero = exp(-dot(hf, hf) * 130.0) * step(0.87, hh) * twinkle * (0.8 + 1.4 * treble);
    stars = stars + u.palette3.rgb * hero * 1.2;

    col = col + (bloom * (0.35 + 0.85 * intensity) + stars * (0.45 + 0.65 * intensity))
        * (0.62 + 0.55 * glow);
    col = hue_rotate(col, u.extra.x);
    return sonora_finish(col);
}
