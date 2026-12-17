# Progress

Verified state of Sonora 0.1.0 (2026-12-16).

## Verified

- **Workspace tests** — `cargo test --workspace` passes:
  - `sonora-core`: 21 passed
  - `sonora-wallpapers`: 5 passed (all built-ins valid and audio-reactive, slot values change with audio, parameters clamp)
  - `sonora-runtime`: 12 passed (library storage, import/export, settings, pause policy, adaptive scale, status)
  - `sonora-audio`: 19 passed, 1 ignored (live loopback smoke test needs an active endpoint)
  - `sonora-desktop`: 11 passed (monitor enumeration, environment probes, autostart)
- **Clippy** — `cargo clippy --workspace --all-targets -- -D warnings` passes.
- **Studio frontend** — `npm run build` (`tsc --noEmit && vite build`) passes.
- **Studio backend** — `cargo check --manifest-path apps/studio/src-tauri/Cargo.toml` passes.
- **Release build** — `npm run tauri build -- --bundles nsis` produces:
  - `apps/studio/src-tauri/target/release/sonora-studio.exe`
  - `apps/studio/src-tauri/target/release/bundle/nsis/Sonora_0.1.0_x64-setup.exe`
- **Built-in renders** — all five built-ins rendered offscreen and inspected by eye; demo vs silent frames differ clearly in mean luma (for example `bass-bloom` 76 vs 55, `aether-dust` 58 vs 37).
- **Worker smoke test (real desktop)** — `sonora-studio.exe --worker --data-dir <temp>` on Windows 11 build 26300, RTX 3060 (Dx12):
  - attached both connected monitors (1920×1080 @ 180 Hz) with `raised=true` (Windows 11 raised desktop path)
  - wrote fresh `status.json` with GPU, audio summary, per-monitor wallpaper and ~52 fps
  - stopped cleanly on `worker.stop` with exit code 0
- **Studio smoke test** — `sonora-studio.exe --minimized --data-dir <temp>`:
  - started WebView2 and spawned the worker with `--parent <studio pid>`
  - worker attached both monitors and wrote fresh status
  - killing the Studio process made the worker log `parent process ... exited; worker stopping` and exit with code 3; no processes were left behind
- **Vault** — project note, three decision records, troubleshooting update, dev log and MOCs updated.

## Not verified

- **Studio UI interaction** — the React UI builds and loads in WebView2, but node wiring, timeline editing, shader editing, image layers, import/export buttons and settings toggles were not clicked through by hand in this pass.
- **Live audio reaction on the desktop** — the worker captured the default output device at 48 kHz, but no music was played during the smoke test to confirm bands move on the desktop. The audio pipeline is covered by unit tests and the ignored live loopback test.
- **Installer run** — the NSIS installer was built but not executed on a clean machine.
- **Pause policies in the real world** — fullscreen, hidden desktop, lock screen and battery pause paths are unit-tested but not exercised on a live session.
- **Long-running stability** — the worker ran for ~10 seconds in the smoke test; no soak test was done.

## Known gaps

- No UI for per-wallpaper parameter overrides on the desktop (`settings.overrides` exists in the model and worker).
- No community gallery or online package sharing; packages are shared as files.
- Windows-only worker (WASAPI loopback, WorkerW/Progman, autostart registry).
- Live loopback test is ignored by default because it needs an active audio endpoint.

## Next steps

- Hands-on Studio pass and a longer desktop soak test with music playing.
- Run the NSIS installer on a clean Windows profile and verify Start menu, uninstall and autostart.
- Optional: parameter override panel, more built-in wallpapers, package drag-and-drop import.
