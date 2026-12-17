// Neon Lattice — a raymarched neon corridor inside a lobed tunnel.
// Bass widens the tunnel, mids tilt the camera and add volumetric haze,
// beat flashes the ring gates with the live spectrum and treble ignites spokes.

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
    let q0 = (suv - vec2<f32>(0.5, 0.5)) * 2.0;
    let q = vec2<f32>(q0.x * aspect, q0.y);
    let t = u.time.x * (0.40 + 0.85 * u.controls.y);

    let bass = clamp(u.audio_a.y, 0.0, 1.3);
    let treble = clamp(u.audio_a.w, 0.0, 1.3);
    let pulse = clamp(u.controls.z, 0.0, 2.0);
    let energy = clamp(u.controls.w, 0.0, 2.0);
    let intensity = clamp(u.controls.x, 0.0, 2.5);
    let glow = clamp(u.extra.y, 0.0, 2.5);
    let warp = clamp(u.extra.z, 0.0, 2.0);

    let radius = 1.02 - 0.14 * bass + 0.035 * sin(t * 0.6);

    // Camera rolls, sways and flies down the corridor.
    let roll = 0.22 * sin(t * 0.19 + warp * 0.5) + u.extra.x * 6.2831853;
    let cr = cos(roll);
    let sr = sin(roll);
    let qr = vec2<f32>(q.x * cr - q.y * sr, q.x * sr + q.y * cr);
    let sway = vec2<f32>(sin(t * 0.29), cos(t * 0.23) * 0.7) * 0.16;
    let ro = vec3<f32>(sway.x, sway.y, -t * 2.6);
    let rd = normalize(vec3<f32>(qr * 0.72, 1.25));

    var pos = ro;
    var hit = false;
    var travel = 0.0;
    var halo = 0.0;
    for (var i = 0; i < 64; i = i + 1) {
        let a = atan2(pos.y, pos.x);
        let wall_r = radius + 0.085 * sin(a * 6.0 + pos.z * 0.85)
            + 0.035 * sin(a * 3.0 - pos.z * 1.6);
        let d = wall_r - length(pos.xy);
        halo = halo + exp(-abs(d) * 5.0) * 0.012;
        if (d < 0.006) {
            hit = true;
            break;
        }
        let step_dist = max(d * 0.80, 0.025);
        pos = pos + rd * step_dist;
        travel = travel + step_dist;
        if (travel > 28.0) {
            break;
        }
    }
    let fog = exp(-travel * 0.075);

    var col = mix(u.palette0.rgb * 0.38, u.palette2.rgb * 0.16, exp(-length(qr) * 1.3));

    // Distant light at the end of the corridor.
    let far_glow = exp(-length(qr) * 2.6) * (0.20 + 0.36 * bass + 0.34 * pulse + 0.16 * energy);
    col = col + mix(u.palette2.rgb, u.palette3.rgb, 0.4) * far_glow * 0.60;

    if (hit) {
        let a = atan2(pos.y, pos.x);
        let a_norm = a / 6.2831853 + 0.5;
        let zc = pos.z * 1.15;
        let zf = fract(zc);

        // Ring gates along the tunnel.
        let ring_d = abs(zf - 0.5);
        let ring_soft = 1.0 - smoothstep(0.0, 0.085, ring_d);
        let ring_core = 1.0 - smoothstep(0.0, 0.028, ring_d);
        let z_band = sonora_band(i32(fract(zf * 0.37 + a_norm * 0.25 + 0.11) * 31.0));

        // Spokes around the tunnel wall.
        let spoke_f = a_norm * 14.0;
        let spoke_d = abs(fract(spoke_f) - 0.5);
        let spoke = 1.0 - smoothstep(0.0, 0.075, spoke_d);
        let spoke_core = 1.0 - smoothstep(0.0, 0.020, spoke_d);
        let a_band = sonora_band(i32(fract(a_norm * 0.93 + 0.13) * 31.0));

        let hue_mix = 0.5 + 0.5 * sin(a + pos.z * 0.32 + t * 0.55);
        let ca = mix(u.palette1.rgb, u.palette2.rgb, hue_mix);
        let cb = mix(u.palette2.rgb, u.palette3.rgb, 0.5 + 0.5 * sin(a * 2.0 - pos.z * 0.27 + 1.3));

        let panel = sonora_noise(vec2<f32>(a * 2.3, zc * 3.1 + 4.7));
        var wall_col = u.palette0.rgb * (0.50 + 1.15 * panel);

        // Neon gate rings, driven per-gate by the spectrum.
        wall_col = wall_col + ca * ring_soft * (0.16 + 1.15 * z_band)
            * (0.62 + 0.70 * intensity + 0.55 * pulse * z_band);
        wall_col = wall_col + vec3<f32>(1.0, 0.93, 0.88) * ring_core * (0.12 + 0.62 * z_band)
            * (0.42 + 0.55 * pulse + 0.32 * intensity);

        // Angular spokes.
        wall_col = wall_col + cb * spoke * (0.10 + 0.85 * a_band)
            * (0.55 + 0.55 * intensity + 0.40 * treble);
        wall_col = wall_col + vec3<f32>(1.0, 0.96, 0.90) * spoke_core * (0.08 + 0.55 * a_band)
            * (0.50 + 0.65 * energy + 0.35 * pulse);

        // Energy pulses slide along the z axis.
        let runner = pow(0.5 + 0.5 * sin(pos.z * 0.50 + t * 2.2 + a * 2.0), 6.0);
        wall_col = wall_col + mix(u.palette1.rgb, u.palette2.rgb, 0.5) * runner
            * (0.08 + 0.35 * pulse + 0.20 * bass) * (0.4 + 0.4 * glow);

        col = wall_col * (0.35 + 0.65 * fog)
            + mix(u.palette2.rgb, u.palette3.rgb, 0.35) * far_glow * 0.35;
    }

    // Volumetric haze and central beam.
    let beam = exp(-dot(qr, qr) * 6.5) * (0.10 + 0.18 * bass + 0.18 * pulse);
    col = col + mix(u.palette2.rgb, u.palette3.rgb, 0.45) * beam * (0.45 + 0.5 * intensity);
    col = col + halo * mix(u.palette1.rgb, u.palette2.rgb, 0.5)
        * (0.40 + 0.45 * intensity + 0.5 * pulse) * (0.35 + 0.65 * glow);

    col = hue_rotate(col, u.extra.x);
    return sonora_finish(col);
}
