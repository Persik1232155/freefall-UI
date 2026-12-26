# Freefall Desktop 0.5.8

The [0.5.8 release](https://github.com/Persik1232155/freefall-UI/releases/tag/desktop-v0.5.8-fresh-consent) includes Linux x86-64 AppImage and Arch/CachyOS packages plus a Windows x86-64 NSIS EXE installer. The exact tested Linux [source](https://github.com/Persik1232155/freefall-UI/commit/a2dcdbbd2774f3554827726cd74b85bc0cad952e) and Windows [build source](https://github.com/Persik1232155/freefall-UI/commit/917f2e4978dbeba6f0a0e6024bd09f4cb4a2f78d) are independently recorded. Upstream remains pinned to v0.3.1; the Linux and Windows derivative applies narrow timer, display-only observer and fresh desktop consent patches.

Native deterministic synthetic-model verification includes fresh original refusal with matching remembered consent, Stop and safe restart, scoped controls, and independent virtual cursor evidence. Linux's previous actual model baseline was 3 exact passes of 12 completed cases. Real-model coverage remains incomplete. The Windows native/package proof passed; the build job's later draft-metadata step failed only after verified proof upload. See [source provenance](desktop/SOURCE_PROVENANCE.md). MSI and macOS packages are not included. The reconciled default-branch source combines platform snapshots and is not a new binary release or independently native-certified.

## Assets

- [Linux AppImage](https://github.com/Persik1232155/freefall-UI/releases/download/desktop-v0.5.8-fresh-consent/Freefall-Desktop-0.5.8-linux-x86_64.AppImage)
- [Arch/CachyOS package](https://github.com/Persik1232155/freefall-UI/releases/download/desktop-v0.5.8-fresh-consent/freefall-desktop-bin-0.5.8-1-x86_64.pkg.tar.zst)
- [Windows NSIS EXE](https://github.com/Persik1232155/freefall-UI/releases/download/desktop-v0.5.8-fresh-consent/Freefall-Desktop-0.5.8-windows-x86_64-setup.exe)
- Linux and Windows SHA-256 checksums and verification metadata on the same release.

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
