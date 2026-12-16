# Sonora

**Music-reactive desktop wallpapers for Windows, built in Rust.**

Sonora is a real-time wallpaper engine and visual creation studio. It captures
whatever is playing on your default audio output with WASAPI loopback, analyses
it on a dedicated thread, and renders GPU-accelerated wallpapers behind your
desktop icons with wgpu. Its studio lets you build wallpapers with a node graph,
layers, timelines, particles, post-processing and WGSL — without leaving the app.

> **Status:** 0.1.0 — in active development. See [PROGRESS.md](PROGRESS.md) for
> the current verified state and known gaps.

## Highlights

- **System audio, no plugins.** Spotify, browsers, games and any other app on
  the default output device are captured through WASAPI loopback.
- **Real music analysis.** 2048-point FFT, 32 log-spaced bands, bass/mid/treble
  splits, spectral-flux beat detection, bass onset detection, tempo estimate,
  envelope smoothing and sensitivity control.
- **wgpu renderer.** HDR scene buffer, alpha/additive layers, GPU particles,
  image layers, bloom, chromatic aberration, grain, vignette, tone mapping and
  custom WGSL shaders validated with naga.
- **Sonora Studio.** Library, live engine preview, node editor, timeline, code
  editor, property inspector, audio analyser, reusable components and settings.
- **Built for the desktop.** Multi-monitor wallpapers, per-monitor assignments,
  DPI-aware physical-pixel rendering, Windows 11 24H2+ raised desktop support,
  adaptive FPS and render scale, fullscreen/battery/hidden-desktop policies,
  tray controls, startup and hot reload.
- **Safe wallpaper packages.** `.sonora` archives contain JSON, images and
  sandboxed WGSL only; packages are validated, size-limited and cannot run
  scripts or reach the system.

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

## Build from source

Requirements: Windows 10/11, Rust 1.95+, Node.js 20+, WebView2 runtime.

```bash
cargo test --workspace
cd apps/studio
npm ci
npm run tauri build -- --bundles nsis
```

The installer is written to `target/release/bundle/nsis/`.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Wallpaper package format](docs/PACKAGE_FORMAT.md)
- [Wallpaper SDK](docs/WALLPAPER_SDK.md)
- [Building and releasing](docs/BUILDING.md)

## License

MIT. See [LICENSE](LICENSE).
