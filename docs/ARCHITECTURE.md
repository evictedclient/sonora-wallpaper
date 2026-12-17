# Architecture

Sonora is split into a reusable Rust workspace and a Tauri v2 desktop app.
The same `sonora-studio.exe` binary is both the Studio window and the desktop
wallpaper worker: when started with `--worker` it skips Tauri entirely and runs
the headless renderer.

```
┌──────────────────────────── sonora-studio.exe (Studio) ───────────────────────────┐
│  React + TypeScript UI (Vite, WebView2)                                           │
│      │ invoke()                                                                   │
│  Tauri commands (apps/studio/src-tauri)                                           │
│      ├─ Library (sonora-runtime)  ──►  %APPDATA%\Sonora\*.json, wallpapers/       │
│      ├─ PreviewState (sonora-render, headless wgpu)  ──►  JPEG frames + live slots│
│      ├─ AudioEngine (sonora-audio)  ──►  spectrum, bands, beat, tempo             │
│      ├─ Tray + autostart + worker supervision                                     │
│      └─ spawns ──►  sonora-studio.exe --worker --parent <pid> --data-dir <dir>    │
└───────────────────────────────────────────────────────────────────────────────────┘
                                      │
┌──────────────────────────── sonora-studio.exe --worker ───────────────────────────┐
│  Worker loop (sonora-runtime::worker)                                             │
│      ├─ AudioEngine (WASAPI loopback or demo signal)                              │
│      ├─ Library hot reload (settings.json mtime, wallpaper.json mtime)            │
│      ├─ MonitorOutput per display: WallpaperWindow + wgpu Surface + Viewport      │
│      ├─ Policies: profile FPS, adaptive scale, fullscreen/hidden/battery/user     │
│      └─ status.json heartbeat, logs/worker.log, worker.stop, parent liveness      │
└───────────────────────────────────────────────────────────────────────────────────┘
```

## Crates

| Crate | Responsibility |
| --- | --- |
| `sonora-core` | Data model (`WallpaperDoc`, layers, graph, timeline, post FX, parameters), graph evaluator, timeline sampling, validation, WGSL prelude + naga validation, `.sonora` packaging, settings and status types |
| `sonora-audio` | WASAPI loopback capture on a dedicated thread, FFT analysis, 32 log bands, beat/bass onset detection, tempo estimate, smoothing, demo signal |
| `sonora-desktop` | DPI-aware monitor enumeration, wallpaper window creation and WorkerW/Progman attachment (including Windows 11 24H2+ raised desktop), environment probes (fullscreen, battery, session lock, hidden desktop), autostart registry entry |
| `sonora-render` | wgpu device/queue setup (headless and desktop), layer pipelines, particle simulation and instancing, image textures, HDR scene target, post-processing chain, readback and JPEG/PNG encoding |
| `sonora-wallpapers` | Five built-in wallpapers and the reactive starter template, all built from shared graph builders and WGSL shaders |
| `sonora-runtime` | Library storage and import/export, settings persistence, worker host, pause/performance policy, adaptive quality, status file, logging |
| `apps/studio` | Tauri backend commands, tray, preview engine, worker supervision; React UI (Library, Studio, Audio, Settings) |

## Audio pipeline

1. `AudioEngine::spawn` starts a capture thread. In `system` mode it opens the
   default render endpoint in loopback mode with WASAPI; in `demo` mode it
   synthesises a deterministic 120 BPM track so wallpapers can be previewed
   without audio playing.
2. Samples are mixed to mono and fed through a 2048-point FFT. Magnitudes are
   grouped into 32 log-spaced bands plus level, bass, low-mid, mid, high-mid and
   treble energies.
3. Spectral flux drives beat detection (decaying `beat` envelope), low-band
   energy drives `bass_pulse`, and beat intervals feed a tempo estimate.
4. Sensitivity and smoothing are applied before publishing an `AudioFrame`
   (bands, 64 waveform samples, envelopes, tempo, energy).
5. The Studio's `AudioEngine` feeds the audio analyser and the live preview;
   the worker has its own `AudioEngine` so the desktop keeps reacting when the
   Studio window is closed.

## Graph and timeline

- A wallpaper's `graph` is a DAG of nodes (audio sources, constants, time,
  oscillator, parameter, math). `sonora-core::graph` evaluates it every frame
  with memoisation; cycles are rejected by validation.
- `graph.outputs` bind a node (or a default value) to a slot:
  `layer:<layer-id>:<slot>` or `post:<slot>`. Layer slots are `intensity`,
  `speed`, `pulse`, `energy`, `hue`, `glow`, `warp`, `reveal`; post slots are
  `bloom`, `vignette`, `exposure`, `grain`, `chromatic`, `saturation`.
- `timeline.tracks` hold keyframes for layer transforms (`x`, `y`, `scale`,
  `rotation`, `opacity`) and post effects. Tracks loop over `timeline.duration`
  and are sampled with smooth interpolation. A track overrides the keyed
  transform or post value; graph outputs drive the remaining slots.
- `doc_has_audio_reactivity` walks incoming edges from every bound output and
  requires at least one audio node upstream. Export and import reject documents
  that fail this check.

## Renderer

- `Renderer::new_headless` (Studio preview, thumbnails, tests) and
  `Renderer::new_desktop` (worker) create a wgpu device with an sRGB-aware
  surface configuration.
- Each `WallpaperInstance` owns compiled layer pipelines (cached by shader
  source + blend mode), uniform buffers, particle state and image textures.
- Layer shaders are compiled as `SHADER_PRELUDE + source`. The prelude supplies
  the fullscreen triangle vertex shader, uniforms, palette, band access,
  transform helper, noise/fbm/hash/hsv helpers and `sonora_finish(col)` which
  outputs premultiplied alpha scaled by layer opacity.
- Blend modes: `alpha` uses premultiplied alpha blending, `additive` uses
  one + one, `screen` uses one + one-minus-source.
- Particles are simulated on the CPU (count, speed, size, drift, turbulence,
  colour A/B) and drawn as instanced quads in the layer pipeline.
- Image layers are uploaded as textures and sampled with a cover-fit,
  transform-aware shader.
- Post chain: HDR scene target → bloom (threshold + separable blur) → composite
  with exposure, chromatic aberration, grain, vignette, saturation, contrast →
  tone map → blit (linear→sRGB encode when the surface format is not sRGB).

## Worker

- Started by the Studio on launch and after apply/assign/settings changes. It
  exits with code 3 when `--parent <pid>` is no longer alive, so it never
  outlives the Studio.
- Every 500 ms it polls environment probes, settings changes (file mtime) and
  writes `status.json` (pid, GPU, profile, audio summary, per-monitor wallpaper,
  FPS, pause reason). Every 3 s it rescans monitors and rebuilds outputs when
  the display layout changes.
- Pause reasons: `fullscreen`, `hidden`, `locked`, `battery`, `user`, `error`.
  When paused the worker keeps the surface but skips rendering.
- Performance profiles: Quality (60 fps, 100% scale), Balanced (45 fps, 90%
  scale, 80% particles), Efficiency (30 fps, 75% scale, 60% particles).
  `adaptive_quality` lowers the render scale when a monitor misses its frame
  budget.
- Stop paths: `worker.stop` file, parent exit, or `worker_stop` command (which
  writes the stop file, waits, then terminates if needed).

## Studio backend

- `bootstrap` returns version, data folder, wallpapers, settings, monitors,
  audio status, autostart state and worker info; thumbnails are generated on
  demand with the headless renderer (640×360 JPEG from a demo audio frame).
- `PreviewState` keeps one headless `Renderer`, a `Viewport` and a
  `WallpaperInstance`. `preview_set_doc` rebuilds the instance only when the
  document or asset hash changes. `preview_frame` renders at the requested
  time with `live`, `demo` or `silent` audio and returns a JPEG data URL plus
  live slot and node values for the UI.
- `validate_doc` returns all issues and the reactivity flag; the Studio blocks
  save/export while issues exist and shows the first issue in a toast.
- Tray menu: Open Sonora Studio, Pause / resume wallpaper, Next wallpaper,
  Quit. Closing the window keeps the app and worker in the tray.
- `--autostart` / `--minimized` start the app hidden in the tray.

## Data folder

```
%APPDATA%\Sonora\
  settings.json
  wallpapers\<id>\wallpaper.json
  wallpapers\<id>\assets\<image files>
  thumbnails\<id>.jpg
  exports\<id>-<version>.sonora
  status.json
  logs\worker.log
  worker.stop
```

`SONORA_DATA_DIR` or `--data-dir <path>` overrides the location. Built-in
wallpaper ids are reserved and cannot be overwritten by user wallpapers;
importing a colliding id adds a `-2`, `-3`, … suffix.

## Security and sandboxing

- Wallpaper shaders are WGSL only, compiled and validated with naga before
  rendering; there is no scripting runtime, no file or network access from
  wallpapers, and shader source is capped at 48 KiB.
- Packages are ZIP archives limited to 64 MiB, 64 entries, 16 MiB per asset and
  4 MiB manifest. Entry paths are checked for traversal, only `wallpaper.json`
  and `assets/*.png|jpg|jpeg` are accepted, and unreferenced assets are dropped.
- Image assets are referenced by relative name only; the library writes them
  under the wallpaper's own `assets/` folder.
- The Studio never sends audio, telemetry or wallpaper data anywhere.
