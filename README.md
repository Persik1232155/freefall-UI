<div align="center">
  <h1>Freefall Desktop</h1>
  <p>A desktop interface for Freefall, built with Tauri 2 and Rust.</p>
  <p><a href="LICENSE"><img alt="MIT + NO CLAUDE 1.0" src="https://img.shields.io/badge/license-MITNC--1.0-red"></a></p>
  <p><a href="https://github.com/Persik1232155/freefall-UI/releases">Download</a> · <a href="desktop/README.md">Build from source</a> · <a href="README.upstream.md">Original README</a> · <a href="https://github.com/walidboulanouar/freefall">Upstream</a></p>
  <img src="desktop/screenshots/assistant.png" width="960" alt="Freefall Desktop in the default Ice blue theme">
</div>

Freefall Desktop adds a native graphical shell to the original Freefall engine. Configure providers, manage tasks, and control sessions without typing commands. The upstream engine is built from pinned v0.3.1 with a task timer patch and display-only client telemetry; its consent gate and action policies remain unchanged.

## Download

| Platform | Status |
| --- | --- |
| Linux x86-64 | Desktop 0.5.8 source; Arch/CachyOS package and AppImage are pending release verification |
| Windows x64 | 0.5.8 port in verification; [original upstream Windows installer](https://github.com/walidboulanouar/freefall/releases/tag/v0.3.1) is separate |
| macOS Apple Silicon | 0.5.8 port in verification; [original upstream macOS installer](https://github.com/walidboulanouar/freefall/releases/tag/v0.3.1) is separate |

The installed app appears as Freefall Desktop. Startup failures produce a private diagnostic report, and compatible Wayland rendering is tried once if an early graphics error is detected. The Linux AppImage needs glibc 2.39 or newer, a graphical session, WebKitGTK 4.1, GTK 3, PipeWire and FUSE support. The launcher offers installation of missing runtime packages on supported distributions, using normal package-manager authorization and signature verification. Make it executable in your file manager and open it. On Arch/CachyOS, the package declares the system dependencies; open it in your graphical package manager if available.

## What's included

- Preview, Guide, and named-application Background tasks; explicit start and screen consent.
- Model-provider settings and a searchable model picker in the composer: configured and live OpenCode models populate automatically, with an optional approved installed-CLI sync. Public registry metadata enriches known models without importing unconnected providers. Compatible models can be selected without leaving the task.
- Ten offline interface languages with a persistent language selector; original engine disclosures and user data remain untouched.
- Auto-growing task composer with optional per-character GSAP cadence-aware rise animation with subtle vertical motion blur, disabled by default.
- A true no-time-limit task option; the user can stop it and all other original safety/model limits remain.
- Saved tasks with labels and pins, manual task queue, session history and local workspace import/export.
- Global shortcut on X11 and Hyprland, visible Stop and separate activity panel. The Hyprland option registers a compositor action and checks for conflicts without modifying configuration files.
- Light and black themes, four six-tone palettes, GSAP and Flip transitions, reduced-motion support.
- Local diagnostics, credential clearing, engine integrity verification and private exports.

<p align="center"><img src="desktop/screenshots/dark.png" width="720" alt="Black theme"><br><img src="desktop/screenshots/motion-drawer-settled.png" width="720" alt="Task settings"><br><img src="desktop/screenshots/models.png" width="720" alt="Provider settings"></p>

## Project structure

- `desktop/` — desktop shell, tests, provider and runner documentation.
- The other directories retain the upstream Freefall source. The Linux desktop release builds the pinned v0.3.1 derivative with timer and display-only client observer patches, recording the upstream commit, patch SHA-256, and built core SHA-256.
- [Build from source](desktop/README.md) · [Windows portability](desktop/WINDOWS.md) · [macOS portability](desktop/MACOS.md)

The Linux release pipeline runs native, packaging and Chromium interface tests. See the release-specific verification evidence for the scope of any desktop, capture or model tests; source changes alone do not establish native operation. No model or screen capture starts simply by opening the shell.

## License

The original desktop fork additions are released under [MIT + NO CLAUDE (MITNC-1.0)](LICENSE). This is a source-available license, not an OSI-approved open-source license. The upstream project and bundled original Freefall engine retain the [MIT license](LICENSE-UPSTREAM); third-party components keep their own licenses. Previous MIT grants are not revoked. See [third-party notices](desktop/THIRD_PARTY_NOTICES.md).

## Contributors

- [Persik1232155](https://github.com/Persik1232155) — fork maintainer.
- [Original Freefall contributors](https://github.com/walidboulanouar/freefall/graphs/contributors) — upstream engine and native clients.

This is an independent community fork, not an official release of the upstream project.
