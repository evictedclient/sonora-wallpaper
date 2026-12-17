// Spectrum Tide — six spectrum ribbons roll across a moonlit sea.
// Each 32-band spectrum sample shapes a crest; bass lifts the whole swell,
// beat sends a sonar ring from the moon and treble glitters in the sky.

fn hue_rotate(c: vec3<f32>, turns: f32) -> vec3<f32> {
    let k = vec3<f32>(0.57735027, 0.57735027, 0.57735027);
    let ang = turns * 6.2831853;
    let cs = cos(ang);
    let sn = sin(ang);
    return c * cs + cross(k, c) * sn + k * dot(k, c) * (1.0 - cs);
}

fn spectrum_at(pos: f32) -> f32 {
    let x = clamp(pos, 0.0, 31.0);
    let i = i32(floor(x));
    let f = fract(x);
    let a = sonora_band(i);
    let b = sonora_band(min(i + 1, 31));
    return mix(a, b, f);
}

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let suv = sonora_scene_uv(uv);
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let t = u.time.x * (0.28 + 0.62 * u.controls.y);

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

    let horizon = 0.54 + 0.010 * sin(t * 0.35);
    let moon_pos = vec2<f32>(0.71, horizon - 0.235);
    let mp = (suv - moon_pos) * vec2<f32>(aspect, 1.0);
    let md = length(mp);
    let moon_r = 0.098;

    // ---------- Sky ----------
    let sky_y = clamp(suv.y / horizon, 0.0, 1.0);
    let sky_top = u.palette0.rgb * 0.50;
    let sky_low = mix(u.palette0.rgb, u.palette0.rgb + u.palette2.rgb * 0.42, 0.60) * 1.12;
    var sky = mix(sky_top, sky_low, pow(sky_y, 1.6));

    // Airglow / high cloud veil.
    let cloud = sonora_fbm(vec2<f32>(suv.x * aspect * 2.4 + t * 0.03, suv.y * 4.5 - t * 0.02));
    let cloud_band = smoothstep(0.48, 0.85, cloud) * (1.0 - smoothstep(0.55, 1.0, sky_y));
    sky = sky + mix(u.palette2.rgb, u.palette1.rgb, 0.65) * cloud_band
        * (0.04 + 0.12 * mid + 0.08 * energy) * (0.4 + 0.6 * warp);

    // Stars above the horizon.
    let sp = vec2<f32>(suv.x * aspect, suv.y) * 46.0;
    let sc = floor(sp);
    let sf = fract(sp) - vec2<f32>(0.5, 0.5);
    let sh = sonora_hash(sc + vec2<f32>(3.1, 7.7));
    let tw = pow(max(0.0, sin(t * (0.8 + sh * 1.6) + sh * 31.0)), 5.0);
    let star = exp(-dot(sf, sf) * 46.0) * step(0.78, sh) * tw
        * (1.0 - smoothstep(0.45, 0.60, suv.y));
    sky = sky + mix(vec3<f32>(1.0, 0.96, 0.86), u.palette2.rgb, 0.3) * star
        * (0.45 + 1.9 * treble + 0.5 * intensity);

    // Low moon with a sonar ring that expands on every beat.
    let ring_r = moon_r + 0.030 + beat_phase * 0.16;
    let sonar = exp(-abs(md - ring_r) * 95.0) * (1.0 - beat_phase)
        * (0.32 + 0.9 * pulse + 0.3 * bass);
    sky = sky + u.palette3.rgb * sonar * 0.9;

    let disc = 1.0 - smoothstep(moon_r - 0.004, moon_r, md);
    let slats = 0.78 + 0.22 * sin(mp.y * 165.0 + sin(mp.x * 36.0 + t * 0.6) * 1.2 - t * 0.5);
    let moon_tex = 0.82 + 0.18 * sonora_fbm(mp * 18.0 + vec2<f32>(t * 0.05, 0.0));
    let moon_glow = exp(-md * 8.5) * (0.42 + 0.35 * bass + 0.45 * pulse);
    sky = sky + u.palette3.rgb * moon_glow * 0.55;
    let moon_col = mix(u.palette3.rgb, vec3<f32>(1.0, 0.98, 0.92), 0.45 * slats)
        * disc * moon_tex * slats * (0.85 + 0.35 * beat + 0.25 * bass);
    sky = sky + moon_col;

    // A carved shadow crescent bites into the moon as bass arrives.
    let bite_d = length(mp - vec2<f32>(0.050 + 0.030 * bass, -0.018));
    let bite = 1.0 - smoothstep(moon_r * 0.84, moon_r * 0.92, bite_d);
    sky = sky - moon_col * bite * 0.60;

    // Warm haze hugging the horizon.
    let haze = exp(-abs(suv.y - horizon) * 20.0) * (0.35 + 0.50 * bass + 0.45 * pulse);
    sky = sky + mix(u.palette2.rgb, u.palette1.rgb, 0.35) * haze * 0.30 * (0.5 + 0.5 * glow);

    var col = vec3<f32>(0.0);
    if (suv.y < horizon) {
        col = sky;
    } else {
        // ---------- Sea ----------
        let sea_y = (suv.y - horizon) / max(1.0 - horizon, 0.001);
        let sea_top = u.palette0.rgb * 0.62;
        let sea_bottom = u.palette0.rgb * 0.22;
        var sea = mix(sea_top, sea_bottom, pow(clamp(sea_y, 0.0, 1.0), 0.75));

        // Moon reflection column.
        let rdx = (suv.x - moon_pos.x) * aspect * 2.6;
        let refl_col = exp(-rdx * rdx);
        let ripple = 0.55 + 0.45 * sin(suv.y * 190.0 - t * 2.4
            + sin(suv.x * 44.0 + t * 0.8 + sea_y * 9.0) * 1.8);
        sea = sea + u.palette3.rgb * refl_col * ripple * exp(-sea_y * 2.3)
            * (0.20 + 0.28 * bass + 0.22 * energy) * (0.7 + 0.5 * glow);
        sea = sea + u.palette1.rgb * 0.08 * smoothstep(0.0, 0.7, sea_y) * (0.5 + glow * 0.4);

        // Six stacked spectrum ribbons rolling toward the viewer.
        var waves = vec3<f32>(0.0);
        for (var k = 0; k < 6; k = k + 1) {
            let fk = f32(k);
            let depth = fk / 5.0;
            let sx = abs(suv.x - 0.5) * 2.0;
            let idx = sx * 30.5 + sin(t * 0.45 + fk * 1.3 + suv.x * 5.0) * 1.2 + fk * 2.1;
            let amp = spectrum_at(idx);
            let base_y = horizon + 0.070 + depth * 0.58
                + (bass * 0.045 + pulse * 0.020) * (0.4 + 0.6 * (1.0 - depth));
            let swell = amp * (0.145 - depth * 0.060)
                * (0.72 + 0.28 * sin(sx * 7.5 + t * 1.2 + fk * 2.0))
                + bass * 0.022 * (1.0 - depth) + pulse * 0.012;
            let wobble = 0.0045 * (1.0 + depth)
                * sin(suv.x * 38.0 + t * (1.7 + depth) + fk * 1.9) * (0.6 + 0.6 * warp);
            let crest_y = base_y - swell + wobble;
            let d = suv.y - crest_y;
            let thickness = 0.006 + depth * 0.008;
            let line = 1.0 - smoothstep(0.0, thickness, abs(d));
            let halo = exp(-abs(d) * (110.0 - fk * 10.0));
            let below = smoothstep(0.0, 0.012, d) * exp(-max(d, 0.0) * 8.5);
            let sheen = 0.5 + 0.5 * sin(suv.x * 80.0 + t * 1.4 + fk * 2.3 + suv.x * 13.0);
            let base_col = mix(u.palette1.rgb, u.palette2.rgb,
                smoothstep(0.05, 0.85, depth + 0.22 * sin(sx * 3.0 + fk)));
            let wave_col = mix(base_col, u.palette3.rgb, (1.0 - depth) * 0.32 + amp * 0.22);
            let lum = (0.45 + 0.75 * amp + 0.35 * bass + 0.5 * pulse)
                * (0.55 + 0.45 * intensity) * 1.05;
            waves = waves + wave_col
                * (line * 1.35 + halo * 0.30 + below * 0.22 * (0.55 + 0.85 * sheen) * amp) * lum;
        }
        sea = sea + waves * (0.72 + 0.45 * glow);

        // Sea mist where waves meet the horizon.
        let mist = exp(-abs(suv.y - horizon - 0.04) * 24.0)
            * (0.10 + 0.25 * treble + 0.15 * pulse);
        sea = sea + mix(u.palette1.rgb, u.palette3.rgb, 0.4) * mist * 0.45;
        col = sea * (1.0 - 0.15 * smoothstep(0.82, 1.0, suv.y));
    }

    col = hue_rotate(col, u.extra.x);
    return sonora_finish(col);
}
