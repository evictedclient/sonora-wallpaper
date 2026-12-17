# Sonora

**Music-reactive desktop wallpapers for Windows, built in Rust.**

Sonora is a real-time wallpaper engine and visual creation studio. It captures
whatever is playing on your default audio output with WASAPI loopback, analyses
it on a dedicated thread, and renders GPU-accelerated wallpapers behind your
desktop icons with wgpu. Its Studio lets you build wallpapers with a node graph,
layers, timelines, particles, post-processing and WGSL — without leaving the app.

> **Status:** 0.1.0. See [PROGRESS.md](PROGRESS.md) for the verified state and
> known gaps.

## Highlights

- **System audio, no plugins.** Spotify, browsers, games and any other app on
  the default output device are captured through WASAPI loopback.
- **Real music analysis.** 2048-point FFT, 32 log-spaced bands, bass/mid/treble
  splits, spectral-flux beat detection, bass onset detection, tempo estimate,
  envelope smoothing and sensitivity control.
- **wgpu renderer.** HDR scene buffer, premultiplied alpha / additive / screen
  layer blending, GPU-drawn particles, image layers, bloom, chromatic
  aberration, grain, vignette, tone mapping and custom WGSL shaders validated
  with naga.
- **Sonora Studio.** Library with live thumbnails, live engine preview, node
  editor, timeline keyframes, WGSL code editor with validation, layer and
  parameter inspector, audio analyser, settings and system tray.
- **Built for the desktop.** Multi-monitor wallpapers, per-monitor assignments,
  DPI-aware physical-pixel rendering, Windows 11 24H2+ raised desktop support,
  adaptive FPS and render scale, fullscreen/battery/hidden-desktop policies,
  tray controls, startup and hot reload.
- **Safe wallpaper packages.** `.sonora` archives contain JSON, images and
  sandboxed WGSL only; packages are validated, size-limited and cannot run
  scripts or reach the system. Every wallpaper must be audio-reactive to be
  exported or imported.

## Built-in wallpapers

| Id | Name | What it does |
| --- | --- | --- |
| `bass-bloom` | Bass Bloom | Warm radial bloom that swells with bass and kicks |
| `spectrum-tide` | Spectrum Tide | Layered spectrum bands rolling like a tide |
| `aether-dust` | Aether Dust | 900 additive particles drifting in a nebula |
| `neon-lattice` | Neon Lattice | Perspective neon grid pulsing with the beat |
| `lumen-ripple` | Lumen Ripple | Concentric light ripples driven by spectrum bands |

All built-ins share nine settings (background, primary, secondary, accent,
intensity, speed, reactivity, glow, warp). The Studio's **New wallpaper** action
starts from the `reactive-starter` template.

## Repository layout

| Path | What it is |
| --- | --- |
| `crates/sonora-core` | Shared data model, node-graph evaluator, WGSL validation, `.sonora` package format, settings |
| `crates/sonora-audio` | WASAPI loopback capture, FFT analysis, beat/bass detection, demo signal |
| `crates/sonora-desktop` | Monitor enumeration, WorkerW/Progman attachment, fullscreen/battery/session probes, autostart |
| `crates/sonora-render` | wgpu renderer, layer pipelines, CPU particle systems, post chain, readback |
| `crates/sonora-wallpapers` | Built-in wallpapers and WGSL shaders |
| `crates/sonora-runtime` | Library storage, worker host, settings hot reload, pause policies, status |
| `apps/studio` | Tauri v2 Studio (React + TypeScript front end, Rust commands, tray) |
| `docs/` | Architecture, package format, wallpaper SDK and build guide |

## Install

Download the latest `Sonora_0.1.0_x64-setup.exe` installer from the
[Releases](https://github.com/evictedclient/sonora-wallpaper/releases) page and
run it. The installer is per-user (no administrator rights needed) and bundles
the WebView2 bootstrapper requirement check.

## Build from source

Requirements: Windows 10/11, Rust 1.95+, Node.js 20+, WebView2 runtime.

```bash
cargo test --workspace
cd apps/studio
npm ci
npm run build
npm run tauri build -- --bundles nsis
```

The installer is written to `target/release/bundle/nsis/` (or
`apps/studio/src-tauri/target/release/bundle/nsis/` when building from the
Studio folder directly).

## Where Sonora keeps its files

`%APPDATA%\Sonora` (override with `SONORA_DATA_DIR` or `--data-dir <path>`):

```
settings.json            active wallpaper, per-monitor assignments, profile, audio settings
wallpapers/<id>/         wallpaper.json + assets/ for every user wallpaper
thumbnails/<id>.jpg      640×360 previews rendered on the GPU
exports/                 exported .sonora packages
status.json              worker heartbeat, GPU, per-monitor FPS and pause reasons
logs/worker.log          worker log
worker.stop              stop request file
```

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Wallpaper package format](docs/PACKAGE_FORMAT.md)
- [Wallpaper SDK](docs/WALLPAPER_SDK.md)
- [Building and releasing](docs/BUILDING.md)
- [Progress and known gaps](PROGRESS.md)

## License

MIT. See [LICENSE](LICENSE).
