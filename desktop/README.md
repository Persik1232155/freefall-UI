# Freefall Desktop 0.5.2

A Tauri 2 shell for the original Freefall v0.3.1 engine on Linux x86-64.

## Build from source

Use a modern Linux distribution with Rust/Cargo, the Tauri 2 Linux prerequisites (GTK 3, WebKitGTK 4.1, AppIndicator and related development libraries), curl, and SHA-256 tools. See the [official Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

From this directory:

```sh
./fetch-core.sh
cd src-tauri
cargo test --release --locked --features tauri/custom-protocol
cargo build --release --locked --features tauri/custom-protocol
```

The fetch script only downloads the original official release and validates its pinned SHA-256. It does not execute the engine. The binary resource is intentionally untracked in git. For a graphical package, install the official Tauri CLI and use `cargo tauri build --bundles appimage`; packaging may require the additional Tauri Linux bundling tools. The published thin AppImage and Arch package are Linux x86-64 builds.

UI tests run in Chromium with mock IPC instead of real capture/model calls. Install Playwright in a local development environment, set `FREEFALL_CHROME` to an installed Chromium executable and run the test scripts:

```sh
node integration-test.cjs
node workspace-test.cjs
node advanced-test.cjs
node palette-test.cjs
node utilities-test.cjs
node motion-test.cjs
```

## Linux startup diagnostics

The launcher uses the desktop binary directly, not the original Freefall executable. On an early failed launch, it captures a bounded, private startup log in $XDG_STATE_HOME/freefall-desktop/startup.log (default ~/.local/state/freefall-desktop/startup.log) and shows an error when the desktop has a dialog helper. A matching early Wayland graphics failure triggers one compatible WebKit renderer retry; the sandbox is unchanged.

Run bash scripts/test-launcher.sh to exercise the launcher with offline mock executables.

## Privacy and platform notes

API keys and tokens are session-only. Model profiles and saved tasks do not include configured credentials. Check prompts for private information before exporting. All engine launches and screen sharing remain subject to the original consent checks. The upstream source is preserved. No Windows desktop build has been verified; see [WINDOWS.md](WINDOWS.md).

[Model providers](PROVIDERS.md) · [Runner](src-tauri/RUNNER.md) · [License](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md)
