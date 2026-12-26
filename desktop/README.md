# Freefall Desktop 0.5.8

A Tauri 2 shell for Freefall v0.3.1. Linux and Windows packaged native clients use narrow timer, visual-only observer and fresh desktop consent patches. The macOS source preserves its separate Swift executor.

## Build from source

Use a modern Linux distribution with Rust/Cargo, the Tauri 2 Linux prerequisites (GTK 3, WebKitGTK 4.1, AppIndicator and related development libraries), curl, and SHA-256 tools. See the [official Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

From this directory, the Linux packaging script builds the pinned core, managed OpenCode resource and desktop packages:

```sh
bash scripts/package-linux.sh /absolute/path/to/output
```

The core build script checks out the pinned upstream commit, verifies and applies the timer, visual-only client observer and fresh desktop consent patches, runs offline tests and builds the AppImage with the upstream packaging script. The artifact SHA-256 and source provenance are generated and included in each package. It does not execute live tasks. The binary resource is intentionally untracked in git. The package recipe includes the verified companion manifest and records the exact resource hashes. The native verification workflows are manual and do not publish. The published thin AppImage and Arch package are Linux x86-64 builds.

UI tests run in Chromium with mock IPC instead of real capture/model calls. Install Playwright in a local development environment, set `FREEFALL_CHROME` to an installed Chromium executable and run the test scripts:

```sh
node integration-test.cjs
node workspace-test.cjs
node advanced-test.cjs
node palette-test.cjs
node utilities-test.cjs
node motion-test.cjs
node composer-test.cjs
node build-locales.cjs
node localization-test.cjs
```

## Linux startup diagnostics

The launcher checks the required runtime libraries before opening the desktop binary. On supported Arch/CachyOS or Debian/Ubuntu systems, missing packages can be installed after approval in a visible package-manager window, using normal system authentication. It refuses to force a partial or full system upgrade, or bypass signature checks. If no approved install is possible, the dialog lists the missing dependencies and recovery guidance. The launcher uses the desktop binary directly, not the original Freefall executable. On an early failed launch, it captures a bounded, private startup log in $XDG_STATE_HOME/freefall-desktop/startup.log (default ~/.local/state/freefall-desktop/startup.log) and shows an error when the desktop has a dialog helper. A matching early Wayland graphics failure triggers one compatible WebKit renderer retry; the sandbox is unchanged.

Run `bash scripts/test-launcher.sh` and `bash scripts/test-preflight.sh` to exercise the launcher and dependency checks with offline fixtures.

## Privacy and platform notes

API keys and tokens are session-only. Model profiles and saved tasks do not include configured credentials. Check prompts for private information before exporting. All engine launches and screen sharing remain subject to explicit per-task consent. GUI-owned Linux and Windows clients disable remembered screen consent; the original action and stop safety checks remain. See [Windows](WINDOWS.md), [macOS](MACOS.md) and [source provenance](SOURCE_PROVENANCE.md).

[Model providers](PROVIDERS.md) · [Runner](src-tauri/RUNNER.md) · [License](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md)

## Interface languages

English, Spanish, French, Brazilian Portuguese, Russian, German, Indonesian, Turkish, Vietnamese and Italian are bundled offline. Select the language in Preferences. Raw engine output, original consent disclosures, provider brands, model IDs and task content are not translated. Edit the source dictionaries in `locales/`, then run `node build-locales.cjs` to regenerate the local scripts.

## Hyprland shortcut

Choose Ctrl+Space or Ctrl+Shift+Space in Preferences and enable the Hyprland shortcut. Freefall registers its dedicated Wayland global-shortcut action and checks the current compositor bindings before adding a session binding. It does not edit your Hyprland configuration or replace a conflicting shortcut. If you reload Hyprland’s configuration, reapply the shortcut in Preferences. The tray remains available. When registered, the shortcut opens or hides the assistant, or stops an active task; closing the idle window keeps the registered shortcut available until Quit. Other Wayland compositors may not support this integration.

The virtual cursor is a separate, click-through visual for an owned task on X11 and Windows. It receives only authenticated numeric geometry after the original consent and only for a bound private application. Preview/Guide proposals do not mean a click happened; completed action feedback is emitted only after the existing native client accepts and executes the original action. It never warps the system pointer and never changes Drive, capture, input, stop or confirmation behavior. Full-screen capture is excluded because the overlay must not alter what the model sees. Wayland/Hyprland private portal streams do not expose an independently verifiable global window origin or selected-window identity; no global cursor is displayed on those sessions until an exact binding and compositor-specific rendering path can be verified.
