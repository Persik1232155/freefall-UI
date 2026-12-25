# Freefall Desktop 0.5.3 — Linux x86-64

A compact, auto-growing task composer with optional typing motion (off by default), searchable OpenCode profiles, recognizable provider logos, color-matched light workspaces, ten offline interface languages and adaptive controls. Startup checks run before the webview and offer safe installation of missing runtime packages on supported distributions. Existing startup diagnostics and the eligible Wayland renderer retry remain available. MITNC-1.0 for original desktop additions; upstream and third-party licenses preserved. Based on the unchanged official Freefall v0.3.1 engine.

- Native workspace, model configuration and local OpenCode profile import.
- Four coordinated palettes, light and black modes, GSAP/Flip layout and navigation transitions.
- Saved tasks, queue, searchable activity, model profiles, workspace JSON import/export, diagnostic reports and integrity checks.
- Explicit consent, visible stop controls, and no automatic capture at startup.

## Assets

- `Freefall-Desktop-0.5.3-linux-x86_64.AppImage` — Ubuntu-compatible thin AppImage, requires glibc >= 2.39 and system GTK3, WebKitGTK 4.1, PipeWire and FUSE.
- `freefall-desktop-bin-0.5.3-1-x86_64.pkg.tar.zst` — Arch/CachyOS package.
- `SHA256SUMS-desktop-0.5.3.txt` — checksums.

Release checksums are generated with each release build. The separately named local-build checksums refer only to the independently verified pre-publication packages.

The preceding 0.5.0 build passed 16/16 native tests and six mock Chromium UI scenarios. This patch is verified by its own CI run before publishing. Original engine checksum verified. Real desktop capture and provider calls were not run. Windows desktop port is not yet a release asset; the upstream Windows MSI is a separate product.
