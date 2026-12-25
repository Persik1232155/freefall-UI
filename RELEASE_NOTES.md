# Freefall Desktop 0.5.8 — release preparation

This source revision updates the desktop shell version to 0.5.8. The original Freefall engine remains pinned to v0.3.1. The timer and display-only client observer patches, original consent and action gates, and existing licenses are unchanged by this version bump.

The intended release will use the revision-1 package names for each platform only after verification. Linux AppImage, Arch/CachyOS, Windows and macOS package availability and test results remain subject to the final verification and release checks. No new release or test result is asserted by this source-only preparation.

Expected Linux asset names, if packages pass verification:

- Freefall-Desktop-0.5.8-linux-x86_64.AppImage
- freefall-desktop-bin-0.5.8-1-x86_64.pkg.tar.zst
- SHA256SUMS-desktop-0.5.8.txt

---

# Freefall Desktop 0.5.7 — Linux x86-64

A compact, auto-growing task composer with optional typing motion (off by default), searchable OpenCode profiles, recognizable provider logos, color-matched light workspaces, ten offline interface languages and adaptive controls. Startup checks run before the webview and offer safe installation of missing runtime packages on supported distributions. Existing startup diagnostics and the eligible Wayland renderer retry remain available. MITNC-1.0 for original desktop additions; upstream and third-party licenses preserved. Based on pinned Freefall v0.3.1, with a timer-only source patch and recorded source and artifact hashes. Consent, stop and action safety policies remain intact.

- Automatic OpenCode provider/model inventory from local configuration, public cache and available local server; direct selection in the model picker. Installed CLI listing is opt-in. No credential imports or implicit model starts.
- Hyprland global shortcut support with explicit GUI opt-in, conflict checks, and session-only binding; open/hide or stop an active task.
- GSAP per-character cadence-aware rise animation with subtle vertical motion blur, off by default.
- Optional no-time-limit until task completion or Stop, with other safety/model limits unchanged.
- Four coordinated palettes, light and black modes, GSAP/Flip layout and navigation transitions.
- Saved tasks, queue, searchable activity, model profiles, workspace JSON import/export, diagnostic reports and integrity checks.
- Explicit consent, visible stop controls, and no automatic capture at startup.

## Assets

- `Freefall-Desktop-0.5.7-linux-x86_64-r2.AppImage` — Ubuntu-compatible thin AppImage, requires glibc >= 2.39 and system GTK3, WebKitGTK 4.1, PipeWire and FUSE.
- `freefall-desktop-bin-0.5.7-2-x86_64.pkg.tar.zst` — Arch/CachyOS package.
- `SHA256SUMS-desktop-0.5.7-r2.txt` — checksums.

Release checksums are generated with each release build. The separately named local-build checksums refer only to the independently verified pre-publication packages.

The preceding 0.5.0 build passed 16/16 native tests and six mock Chromium UI scenarios. This patch is verified by its own CI run before publishing. The built derivative engine checksum and patch provenance are verified. Real desktop capture and provider calls were not run. Platform packages are added to the same 0.5.7 release after their own native verification. The original upstream installers are distinct from this desktop shell. The second Linux build retains application version 0.5.7 and uses package revision 2.
