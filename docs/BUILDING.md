# Building and releasing

## Requirements

- Windows 10 or 11 (x64)
- Rust 1.95+ with the MSVC toolchain (`rustup default stable-msvc`)
- Node.js 20+ and npm
- WebView2 runtime (preinstalled on Windows 11; the installer checks for it)
- A Vulkan or DX12 capable GPU for rendering

## Workspace tests

```bash
cargo test --workspace
```

The workspace covers `sonora-core`, `sonora-audio`, `sonora-desktop`,
`sonora-render`, `sonora-wallpapers` and `sonora-runtime`. The Studio backend
(`apps/studio/src-tauri`) is excluded from the workspace and checked separately.

`sonora-audio` has one ignored live-loopback smoke test that needs an active
audio endpoint:

```bash
cargo test -p sonora-audio -- --ignored
```

## Studio development

```bash
cd apps/studio
npm ci
npm run tauri dev
```

`npm run tauri dev` starts Vite on `http://127.0.0.1:1420` and launches the
Studio with hot reload. The Studio starts the wallpaper worker automatically
(`sonora-studio.exe --worker --parent <pid> --data-dir <dir>`).

Frontend-only checks:

```bash
cd apps/studio
npm run build          # tsc --noEmit && vite build
```

Studio backend check:

```bash
cargo check --manifest-path apps/studio/src-tauri/Cargo.toml
```

## Building the installer

```bash
cd apps/studio
npm ci
npm run tauri build -- --bundles nsis
```

Outputs:

- `apps/studio/src-tauri/target/release/sonora-studio.exe` — Studio + worker
- `apps/studio/src-tauri/target/release/bundle/nsis/Sonora_0.1.0_x64-setup.exe` —
  per-user NSIS installer

The installer registers `Sonora` in the Start menu and Apps list. Autostart is
opt-in from **Settings → Launch at startup**, which writes
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Sonora` with
`--autostart`.

## Running the worker directly

```bash
sonora-studio.exe --worker --data-dir "C:\path\to\data"
```

Optional flags:

- `--parent <pid>` — exit with code 3 when that process exits.
- `--data-dir <path>` — override `%APPDATA%\Sonora` (also `SONORA_DATA_DIR`).

Studio flags:

- `--autostart` / `--minimized` — start hidden in the tray.
- `--data-dir <path>` — use an alternate data folder.

Worker exit codes: `0` normal stop, `1` startup/library error, `2` GPU error,
`3` parent exited.

## CI

`.github/workflows/ci.yml` runs on pushes to `main` and on pull requests:

1. **rust** — `cargo test --workspace` and
   `cargo clippy --workspace --all-targets -- -D warnings`.
2. **studio** — `npm ci`, `npm run build` and
   `cargo check --manifest-path apps/studio/src-tauri/Cargo.toml`.

## Release

`.github/workflows/release.yml` runs on tags matching `v*`:

1. Installs Node and Rust on `windows-latest`.
2. Runs `npm ci` in `apps/studio`.
3. Uses `tauri-apps/tauri-action` to build the NSIS installer and attach it to
   a GitHub release named after the tag.

To cut a release:

```bash
git tag v0.1.0
git push origin v0.1.0
```

The workflow creates the GitHub release and uploads
`Sonora_0.1.0_x64-setup.exe`.

## Troubleshooting

- **Preview says GPU unavailable** — update the graphics driver; wgpu needs
  DX12 or Vulkan. Check `logs/worker.log` in the data folder.
- **Worker not running** — open **Settings → Engine** for the worker log tail
  and status. `worker.stop` in the data folder requests a clean stop.
- **No audio reaction** — check **Audio** view: the source must be `System
  audio` and the device must be playing. Use `Demo signal` to test wallpapers
  without audio.
- **Wallpaper does not appear on the desktop** — Windows 11 24H2+ uses the
  raised desktop; Sonora attaches behind icons via WorkerW/Progman. Check
  `status.json` for per-monitor pause reasons (`fullscreen`, `hidden`,
  `locked`, `battery`, `user`).
- **Reset settings** — close Sonora, delete `%APPDATA%\Sonora\settings.json`
  and restart.
