# Components

Map of the pieces in Sonora and where they live.

## Workspace crates

| Crate | Key files | Responsibility |
| --- | --- | --- |
| `crates/sonora-core` | `model.rs` | `WallpaperDoc`, layers, parameters, graph, timeline, post FX, limits, defaults, parameter resolution |
| | `graph.rs` | Node specs and per-frame evaluator (audio, sources, math), output slot resolution |
| | `timeline.rs` | Looping keyframe sampling for layer transforms and post effects |
| | `validate.rs` | `validate_issues`, `validate_document`, `doc_has_audio_reactivity` |
| | `shader.rs` | WGSL prelude (`SHADER_PRELUDE`), image layer shader, naga validation, colour helpers |
| | `package.rs` | `.sonora` pack/unpack with limits and path checks |
| | `settings.rs` | `Settings`, `AudioSettings`, `PerformanceProfile`, `WorkerStatus`, `MonitorStatus` |
| | `audio.rs` | `AudioFrame` (bands, waveform, envelopes, tempo) and `demo_at` / `silent` |
| `crates/sonora-audio` | `lib.rs`, capture/analysis modules | `AudioEngine`, WASAPI loopback capture thread, FFT, 32 bands, beat/bass/tempo detection, demo source |
| `crates/sonora-desktop` | `lib.rs` and modules | Monitor enumeration, `WallpaperWindow` creation, WorkerW/Progman attach, environment probes, autostart registry |
| `crates/sonora-render` | `gpu.rs` | wgpu instance/adapter/device/queue, headless and desktop renderers |
| | `instance.rs` | `WallpaperInstance`: compiled layer pipelines, uniforms, particles, image textures, slot evaluation |
| | `particles.rs` | CPU particle simulation and instance buffer |
| | `shaders.rs` | Scene/post/blit shader sources and pipeline builders |
| | `viewport.rs` | `Viewport` render targets, post chain, readback, `render_thumbnail`, JPEG/PNG encode |
| | `examples/builtin_preview.rs` | Renders built-in wallpapers to JPEG files |
| | `examples/fbm_debug.rs` | Noise seam debug renderer |
| `crates/sonora-wallpapers` | `lib.rs`, `shaders/*.wgsl` | Five built-ins, `starter_template()`, shared graph builder, tests |
| `crates/sonora-runtime` | `library.rs` | `Library`: data folder layout, settings, user docs, thumbnails, import/export, unique ids |
| | `worker.rs` | `run_worker`: per-monitor outputs, hot reload, monitor rescan, status heartbeat, parent liveness |
| | `policy.rs` | Pause reasons, target FPS, adaptive render scale |
| | `status.rs` | `status.json` read/write/freshness, worker log |

## Studio backend (`apps/studio/src-tauri`)

- `src/main.rs` — `--worker` dispatch to `sonora_runtime::run_worker`, otherwise starts Tauri.
- `src/lib.rs` — `AppState`, `PreviewState`, tray, worker supervision and commands:
  - Library: `bootstrap`, `list_wallpapers`, `load_wallpaper`, `thumbnail`, `refresh_thumbnail`, `save_wallpaper`, `new_wallpaper`, `duplicate_wallpaper`, `delete_wallpaper`, `rename_wallpaper`, `import_package`, `export_package`.
  - Desktop: `apply_wallpaper`, `assign_monitor`, `get_monitors`, `get_settings`, `update_settings`, `set_audio_settings`, `audio_status`, `audio_frame`.
  - Worker: `worker_status`, `worker_start`, `worker_stop`.
  - Preview/validation: `preview_set_doc`, `preview_frame`, `validate_doc`, `validate_shader_source`.
  - Utilities: `reveal_path`, `open_data_dir`.
- `tauri.conf.json` — window, NSIS bundle, icons, identifier `com.sonora.wallpaper`.
- `capabilities/default.json` — Tauri v2 permissions.

## Studio frontend (`apps/studio/src`)

| File | Role |
| --- | --- |
| `main.tsx` | React entry, bundled fonts (Bricolage Grotesque, Instrument Sans, JetBrains Mono) |
| `App.tsx` | Bootstrap, polling (worker/audio/settings/wallpapers/monitors), view routing, toasts, Studio open/close |
| `api.ts` | Typed `invoke` wrappers, base64 file helper, error formatting |
| `types.ts` | TypeScript mirrors of Rust contracts |
| `nodeCatalog.ts` | Node palette metadata, slot lists, default node params |
| `styles.css` | Design system: ink/panel/solar/mint/rose/lilac tokens, layout, components |
| `components/Sidebar.tsx` | Navigation and live desktop/engine status |
| `components/LibraryView.tsx` | Hero, wallpaper grid, filters, apply/remix/edit/export/delete/import, new-wallpaper modal, per-monitor assignments |
| `components/StudioView.tsx` | Studio shell: load/save/export/remix, undo/redo, layers/params panels, preview loop, center tabs, keyboard shortcuts |
| `components/NodeEditor.tsx` | Pan/zoom canvas, node dragging, socket wiring, wire selection, node palette, delete shortcuts |
| `components/Inspector.tsx` | Node inspector, layer inspector (transform, palette, kind settings), wallpaper meta, graph outputs editor |
| `components/TimelineEditor.tsx` | Duration, tracks, keyframe strip and editors, add track |
| `components/CodeEditor.tsx` | WGSL editor with line numbers, debounced apply/validation, error display, API reference |
| `components/PostPanel.tsx` | Post FX sliders |
| `components/AudioView.tsx` | Spectrum/waveform canvases, live meters, source/sensitivity/smoothing controls, device status |
| `components/SettingsView.tsx` | Profiles, pause/startup toggles, engine controls, monitor status, worker log, about/data folder |
| `components/Icons.tsx` | Inline SVG icon set |

## Built-in wallpapers

| Id | Layers | Notes |
| --- | --- | --- |
| `bass-bloom` | Shader | Radial bloom, bass-driven core, beat ring |
| `spectrum-tide` | Shader | Layered spectrum bands and horizon glow |
| `aether-dust` | Shader + particles (`dust`, 900) | Nebula with additive dust |
| `neon-lattice` | Shader | Perspective neon grid with beat pulses |
| `lumen-ripple` | Shader | Concentric ripples driven by bands |
| `reactive-starter` | Shader (template) | Starting point for new wallpapers |

All built-ins share nine parameters (`bg`, `primary`, `secondary`, `accent`,
`intensity`, `speed`, `reactivity`, `glow`, `warp`) and a common graph builder
(audio nodes → smooth envelopes → intensity/speed/pulse/energy/glow/warp →
layer and post outputs).

## On-disk formats

- `settings.json` — active wallpaper, per-monitor assignments, overrides,
  profile, pause policies, audio settings, startup flag.
- `wallpapers/<id>/wallpaper.json` + `assets/` — user wallpaper documents.
- `thumbnails/<id>.jpg` — 640×360 previews.
- `exports/<id>-<version>.sonora` — exported packages.
- `status.json` — worker heartbeat and per-monitor status.
- `logs/worker.log` — worker log lines.
- `worker.stop` — stop request file.
