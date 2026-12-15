# Ghyna Rust

Native Windows notch written in Rust (Win32, Direct2D, DirectComposition, DirectWrite). This repository is the new project; the legacy Tauri/WebView2 Ghyna lives in a separate archived repository. The two apps use separate executables, install locations, and data locations.

Status: **M1 prototype** (transparency + idle eyes gate). The eight pages are not built yet.

Design contract: [`docs/design.md`](docs/design.md).

## Prototype behaviour

- Matte black top-attached pill with concave upper ears, plinth, and brass line.
- For the first 6 seconds: real local clock and battery percentage (no weather yet; no fake data).
- After 6 seconds: interactive parchment eyes with pupils following the cursor within 250 DIP, blinking, hover widening/looking up, and sleeping after 30 seconds idle. Any activity wakes them.
- Hover for 120 ms or click opens the Kini panel skeleton; leaving closes it after 260 ms. It contains the eight labelled tabs in the fixed order Kini, Musik, Tugas, Fokus, Air, Rak, Klip, Notif. Only Kini has prototype content so far.
- Outside the silhouette is transparent and click-through (shaped window region + `WM_NCHITTEST`).
- Prototype hotkeys (development only):
  - `Ctrl+Alt+Q` quit.
  - `Ctrl+Alt+P` toggle the panel open/closed.

Not included in M1: music/lyrics, notifications, clipboard history, tasks, focus timer, water, shelf, settings, tray icon, persistence.

## Build

The project is built on Windows by GitHub Actions (`windows-latest`). The workflow compiles tests and the release executable, builds an NSIS installer, and uploads it as the `GhynaRust-setup` artifact. No signing is configured yet, so SmartScreen will warn.

The installer is per-user and installs to `%LOCALAPPDATA%\Programs\GhynaRust`. It never touches the legacy Ghyna installation or data.

Local `cargo check` requires the MSVC linker; without it, iterate through the CI build.
