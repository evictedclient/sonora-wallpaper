# Progress

Verified state of Sonora 0.1.0 (2026-12-17, released).

## Release

- Tag `v0.1.0` points to commit `281427d` on `main`.
- GitHub release: https://github.com/evictedclient/sonora-wallpaper/releases/tag/v0.1.0
- Release asset: `Sonora_0.1.0_x64-setup.exe` (5,018,359 bytes), built and published by the Release workflow (run `50092282893`).
- Local build from the tag commit: `apps/studio/src-tauri/target/release/sonora-studio.exe` and `apps/studio/src-tauri/target/release/bundle/nsis/Sonora_0.1.0_x64-setup.exe` (4.85 MiB).
- Issues #1–#4 are closed; PRs #5 (audio) and #6 (desktop) are merged.

## Verified

- **Workspace tests** — `cargo test --workspace` passes (71 passed, 1 ignored):
  - `sonora-core`: 22 passed
  - `sonora-wallpapers`: 5 passed (all built-ins valid and audio-reactive, slot values change with audio, parameters clamp, starter id reserved)
  - `sonora-runtime`: 14 passed (library storage, id traversal and long-id collision checks, image asset round trip, import/export, settings, pause policy, adaptive scale, status)
  - `sonora-audio`: 19 passed, 1 ignored (live loopback smoke test needs an active endpoint)
  - `sonora-desktop`: 11 passed (monitor enumeration, environment probes, autostart)
- **Clippy** — `cargo clippy --workspace --all-targets -- -D warnings` passes with local Rust 1.95.0 and with Rust 1.100.1 (the stable version CI uses).
- **CI** — run `50090663802` on `281427d` is green: Rust workspace (tests, clippy) and Studio frontend and backend (npm build, `cargo check`).
- **Studio frontend** — `npm run build` (`tsc --noEmit && vite build`) passes.
- **Studio backend** — `cargo check --manifest-path apps/studio/src-tauri/Cargo.toml` passes.
- **Built-in renders** — all five built-ins rendered offscreen and inspected by eye; demo vs silent frames differ clearly in mean luma (for example `bass-bloom` 76 vs 55, `aether-dust` 58 vs 37).
- **Worker smoke test (final tag executable, real desktop)** — `sonora-studio.exe --worker --data-dir <temp>` on Windows 11 build 26300, RTX 3060 (Dx12):
  - attached DISPLAY1, DISPLAY2 and DISPLAY3 (1920×1080 @ 180 Hz) with `raised=true` (Windows 11 raised desktop path)
  - wrote fresh `status.json` with GPU, audio summary (default output, 48 kHz), per-monitor wallpaper and ~52 fps
  - stopped cleanly on `worker.stop` with exit code 0; no processes left behind
- **Studio smoke test** — `sonora-studio.exe --minimized --data-dir <temp>`:
  - started WebView2 and spawned the worker with `--parent <studio pid>`
  - killing the Studio process made the worker log `parent process ... exited; worker stopping` and exit with code 3; no processes were left behind
- **Vault** — project note, decision records, troubleshooting notes, dev log and MOCs updated.

## Audit follow-up (commit `3052278`)

- Closing the Studio window now hides it to the tray instead of quitting.
- `load_wallpaper` returns referenced image assets (base64), so image layers reopen in the Studio.
- Closing a dirty Studio tab aborts when the save fails instead of dropping edits.
- `Library` validates ids: traversal ids are rejected for load/delete/thumbnail, `reactive-starter` is reserved (`is_builtin_id`), long collision ids stay inside 64 characters, and `sanitize_id` truncates to the same limit.
- Timeline sampling no longer clones and sorts keys every frame.
- Shader validation state resets on layer switch or external document change; a no-op edge filter was removed from layer deletion.
- SDK and architecture docs now match the evaluator defaults (unconnected `a`/`b` = 0, `t` = 0.5), timeline overrides, and the `u.audio_c` layout (low-mid, high-mid, tempo/180, has-tempo).
- Clippy fixes for newer stable toolchains: FFT bit-reversal loop iterates the table directly; JPEG readback uses `as_chunks::<4>()`.

## Post-tag follow-up (on `main`, after the v0.1.0 tag)

- `TimelineTrack::sample` keeps the sorted-window tie-break for duplicate keyframe times: the last key of a duplicate group is the left anchor once `t` is past it, and the first key is the anchor at or before it. The scan is still allocation-free; a duplicate + unsorted key test covers it (`sonora-core` now has 22 tests).
- Removed two redundant `reactive-starter` checks now covered by `is_builtin_id`.
- Verified locally with `cargo test -p sonora-core -p sonora-runtime` (22 + 14 passed) and clippy with Rust 1.95.0 and 1.100.1. CI runs the full workspace suite on this commit. The v0.1.0 release asset predates this fix.

## Not verified

- **Studio UI interaction** — the React UI builds and loads in WebView2, but node wiring, timeline editing, shader editing, image layers, import/export buttons, settings toggles, tray-on-close and the save-failure close path were not clicked through by hand in this pass.
- **Live audio reaction on the desktop** — the worker captured the default output device at 48 kHz, but no music was played during the smoke test to confirm bands move on the desktop. The audio pipeline is covered by unit tests and the ignored live loopback test.
- **Installer run** — the NSIS installer was built (locally and by CI) but not executed on a clean machine.
- **Pause policies in the real world** — fullscreen, hidden desktop, lock screen and battery pause paths are unit-tested but not exercised on a live session.
- **Long-running stability** — the worker ran for ~10 seconds in the smoke tests; no soak test was done.

## Known gaps

- No UI for per-wallpaper parameter overrides on the desktop (`settings.overrides` exists in the model and worker).
- No community gallery or online package sharing; packages are shared as files.
- Windows-only worker (WASAPI loopback, WorkerW/Progman, autostart registry).
- Live loopback test is ignored by default because it needs an active audio endpoint.

## Next steps

- Hands-on Studio pass and a longer desktop soak test with music playing.
- Run the NSIS installer on a clean Windows profile and verify Start menu, uninstall and autostart.
- Optional: parameter override panel, more built-in wallpapers, package drag-and-drop import.
