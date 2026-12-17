# Wallpaper SDK

This guide covers everything a wallpaper document can contain: layers,
parameters, graph nodes, outputs, timeline tracks, post effects and the WGSL
shader API. The Studio edits the same document model; you can also author
`wallpaper.json` by hand and import it as a `.sonora` package.

## Document model

A wallpaper is a `WallpaperDoc` (see [PACKAGE_FORMAT.md](PACKAGE_FORMAT.md) for
the JSON shape):

- **parameters** — user-facing settings (number, color, boolean, select).
- **layers** — draw-ordered stack (first layer is drawn first). Each layer is a
  shader, particle system or image with a blend mode, transform and 4-colour
  palette.
- **graph** — audio-reactive logic evaluated every frame; outputs drive layer
  slots and post effects.
- **timeline** — looping keyframe tracks layered on top of graph outputs.
- **post** — bloom, exposure, vignette, grain, chromatic aberration, saturation
  and contrast.

## Parameters

Parameters are resolved into a `ParamMap` before rendering. They can be used by:

- `param` graph nodes (numeric parameters only),
- layer palette slots via `param:<key>` (colour parameters only),
- particle colours via `param:<key>` (colour parameters only).

The desktop worker uses parameter defaults unless `settings.overrides` has an
entry for the wallpaper.

## Layers

### Shader layers

A shader layer contains WGSL source. Sonora prepends a fixed prelude and
compiles `prelude + source` with naga. Your source must define:

```wgsl
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    // ...
    return sonora_finish(colour);
}
```

Do not redefine the vertex entry point, bind groups or the uniform struct.

### Particle layers

Particles are simulated on the CPU and drawn as additive or blended quads.

| Field | Meaning | Range |
| --- | --- | --- |
| `count` | Number of particles | 8–4096 |
| `color_a`, `color_b` | Particle colours (hex or `param:<key>`) | colour spec |
| `speed` | Base drift speed | 0–8 |
| `size` | Particle size multiplier | 0.05–8 |
| `drift` | Horizontal drift bias | −4–4 |
| `turbulence` | Swirl / noise amount | 0–8 |

Particle layers respond to the layer slots `intensity`, `speed`, `pulse`,
`energy`, `glow` and `warp`.

### Image layers

Image layers reference an asset stored under `assets/` in the package
(`.png`, `.jpg` or `.jpeg`). The image is cover-fitted into the layer quad,
transformed by the layer transform, and brightened by `intensity` and `pulse`.

## Graph nodes

The evaluator supports these node kinds. Inputs are named `a`, `b` and `t`
(mix amount).

### Audio

| Kind | Output |
| --- | --- |
| `audio.level` | Smoothed RMS loudness |
| `audio.bass` | 30–140 Hz energy |
| `audio.low_mid` | 140–400 Hz energy |
| `audio.mid` | 400–1200 Hz energy |
| `audio.high_mid` | 1.2–3.5 kHz energy |
| `audio.treble` | 3.5–16 kHz energy |
| `audio.beat` | Decaying beat envelope |
| `audio.bass_pulse` | Decaying kick / bass onset envelope |
| `audio.beat_phase` | 0–1 position inside the beat |
| `audio.tempo` | Estimated BPM ÷ 180 |
| `audio.band` | One of 32 log bands (`index` 0–31) |
| `audio.wave` | One of 64 waveform samples (`index` 0–63) |

### Sources

| Kind | Output | Parameters |
| --- | --- | --- |
| `const` | Fixed number | `value` |
| `param` | Numeric parameter | `key` |
| `time` | Scene time × `scale` + `offset` | `scale`, `offset` |
| `oscillator` | Free-running LFO | `freq`, `phase`, `min`, `max`, `shape` (`sine`, `triangle`, `saw`, `square`) |

### Math

| Kind | Inputs | Output |
| --- | --- | --- |
| `math.add` | a, b | a + b |
| `math.sub` | a, b | a − b |
| `math.mul` | a, b | a × b |
| `math.div` | a, b | a ÷ b (b is never zero) |
| `math.min` / `math.max` | a, b | smaller / larger |
| `math.pow` | a, b | a^b |
| `math.abs` | a | \|a\| |
| `math.clamp` | a | clamp(a, `min`, `max`) |
| `math.map_range` | a | remap a from `in_min..in_max` to `out_min..out_max` (optional clamp) |
| `math.mix` | a, b, t | mix(a, b, t) |
| `math.smoothstep` | a | smoothstep(`edge0`, `edge1`, a) |
| `math.step` | a | 0 below `edge`, 1 at/above |
| `math.sine` | a | sin(a) |
| `math.smooth` | a | attack/release envelope follower (`attack`, `release` seconds) |
| `math.wrap01` | a | fractional part of a |

Unconnected inputs evaluate to 0; the `t` input of `math.mix` evaluates to 0.5 when unconnected. Nodes with no inputs ignore incoming wires.

## Graph outputs

Outputs connect the graph to rendering. Each output has:

- `slot` — `layer:<layer-id>:<slot>` or `post:<slot>`
- `node` — a node id, or `null` to use `default`
- `default` — fallback value

Layer slots:

| Slot | Effect |
| --- | --- |
| `intensity` | Overall layer energy / brightness |
| `speed` | Animation speed multiplier |
| `pulse` | Beat pulse amount |
| `energy` | Sustained energy amount |
| `hue` | Hue rotation (shader-defined) |
| `glow` | Glow / bloom contribution |
| `warp` | Distortion amount |
| `reveal` | Visibility / reveal amount |

Post slots: `bloom`, `vignette`, `exposure`, `grain`, `chromatic`,
`saturation`. A bound post output overrides the static `post` value.

## Timeline

Tracks animate layer transforms (`x`, `y`, `scale`, `rotation`, `opacity`) and
post effects (`bloom`, `vignette`, `exposure`, `grain`, `chromatic`,
`saturation`). Keyframes are `{ "t": seconds, "value": number }`; tracks loop
over `timeline.duration` and are sampled with smooth interpolation. Timeline
a track overrides the keyed transform or post value, while the other slots still
follow the graph (for example, scale keyframes set the layer scale while
`intensity` still follows the music).

## WGSL shader API

### Uniforms

| Uniform | Components |
| --- | --- |
| `u.resolution` | `x` width, `y` height, `z` 1/width, `w` 1/height (physical pixels) |
| `u.time` | `x` seconds, `y` delta time, `z` timeline position, `w` layer opacity |
| `u.audio_a` | `x` level, `y` bass, `z` mid, `w` treble |
| `u.audio_b` | `x` beat, `y` beat phase, `z` bass pulse, `w` energy |
| `u.audio_c` | `x` low-mid, `y` high-mid, `z` tempo/180, `w` 1 when a tempo is known, else 0 |
| `u.controls` | `x` intensity, `y` speed, `z` pulse, `w` energy |
| `u.extra` | `x` hue, `y` glow, `z` warp, `w` reveal |
| `u.transform` | `x` offset x, `y` offset y, `z` scale, `w` rotation (radians) |
| `u.palette0..3` | Layer palette slots 0–3 as linear RGB (`rgb`) |
| `u.bands` | 32 spectrum bands packed 4 per `vec4` |

### Helper functions

| Function | Purpose |
| --- | --- |
| `sonora_band(i: i32) -> f32` | Spectrum band `i` (0–31, clamped) |
| `sonora_scene_uv(uv) -> vec2<f32>` | Applies the layer transform (offset, scale, rotation) around the centre |
| `sonora_hash(p) -> f32` | Stable GPU hash (Hoskins-style) |
| `sonora_noise(p) -> f32` | Smooth value noise |
| `sonora_fbm(p) -> f32` | 4-octave fractal noise |
| `sonora_hsv(h, s, v) -> vec3<f32>` | HSV to RGB |
| `sonora_finish(col: vec3<f32>) -> vec4<f32>` | Premultiplied, opacity-aware output |

`sonora_tex` (`texture_2d<f32>`) and `sonora_samp` (sampler) are bound for
every layer; shader layers normally ignore them.

### Output convention

Return `sonora_finish(col)` from `fs_main`. It multiplies colour by layer
opacity and returns premultiplied alpha, which is required for correct blending
in `alpha`, `additive` and `screen` modes and for timeline fades. Colours are
linear RGB in the HDR scene buffer; values above 1.0 feed bloom.

### Example: reactive rings

```wgsl
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let p = (sonora_scene_uv(uv) - vec2<f32>(0.5, 0.5))
        * vec2<f32>(u.resolution.x / max(u.resolution.y, 1.0), 1.0);
    let r = length(p);
    let t = u.time.x * (0.4 + 0.6 * u.controls.y);
    let bass = u.audio_a.y;
    let pulse = clamp(u.controls.z, 0.0, 2.0);
    let intensity = clamp(u.controls.x, 0.0, 2.5);
    let glow = clamp(u.extra.y, 0.0, 2.0);

    let rings = pow(0.5 + 0.5 * sin(r * 34.0 - t * 2.0 - bass * 8.0), 3.5);
    let bands = 0.35 + 0.65 * sonora_band(i32(clamp(r * 9.0, 0.0, 31.0)));

    var col = u.palette0.rgb * (0.55 + 0.45 * (1.0 - smoothstep(0.0, 1.2, r)));
    col = col + u.palette1.rgb * rings * bands * (0.25 + 0.75 * bass + 0.35 * u.audio_b.x)
        * (0.45 + 0.55 * intensity) * (0.6 + 0.6 * glow);
    col = col + u.palette2.rgb * exp(-r * 4.0)
        * (0.18 + 0.45 * u.controls.w + 0.65 * pulse) * (0.5 + 0.5 * intensity);
    col = col + u.palette3.rgb * exp(-r * r * 26.0) * (0.25 + 1.30 * pulse + 0.45 * bass);
    return sonora_finish(col);
}
```

## Authoring workflow

1. **Studio → New wallpaper** creates a copy of the `reactive-starter`
   template with a shader layer, palette parameters and a working audio graph.
2. Edit layers, parameters, graph and timeline; the preview updates live with
   the **Demo signal** (synthetic 120 BPM track), **Live audio** (system
   loopback) or **Silent**.
3. Use **Shader code** to edit WGSL; validation errors appear under the editor
   and the preview keeps the last valid frame until the shader compiles.
4. **Save** validates the document and refreshes the library thumbnail.
5. **Export** writes a `.sonora` package to `exports/`; share it or import it
   on another PC.

## Best practices

- Keep shaders resolution-independent: use `u.resolution` aspect and
  `sonora_scene_uv` instead of hard-coded pixel sizes.
- Use `sonora_finish(col)` for every return path so opacity and blending work.
- Drive at least one layer or post slot from an audio node; otherwise the
  wallpaper is rejected on export.
- Use `math.smooth` for attack/release envelopes on raw audio values, and
  `math.map_range` to map audio levels into useful parameter ranges.
- Keep colours in linear space; palette slots are already linearised.
- Use `param:<key>` palette references so users can recolour a wallpaper from
  its settings without editing shaders.
