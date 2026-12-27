# Freefall Desktop 0.5.8 — release source map

The Linux and Windows binaries come from separate, exact tested source trees. This release coordination commit is based on the Linux source; it adds this source map and publication workflow, not product changes. The Windows source is linked separately rather than represented as an untested merged tree.

| Platform | Exact staged source | Verification |
| --- | --- | --- |
| Linux x86_64 (X11) | [e71ce305](https://github.com/Persik1232155/freefall-UI/tree/e71ce305729eabf9ad3d06e3380f699de7bdaf34) | [Native deterministic build](https://github.com/Persik1232155/freefall-UI/actions/runs/52032226364) |
| Windows x86_64 | [bad3f758](https://github.com/Persik1232155/freefall-UI/tree/bad3f75835bfc8a7dda2418b7db451a0d0bd1951) | [Installed native verification](https://github.com/Persik1232155/freefall-UI/actions/runs/52032318245) |

The publishing workflow re-verifies the immutable staging artifacts and their file hashes before creating or publishing the release.

## Scope

- Linux: X11 deterministic local protocol fixtures, compact launcher, native ghost cursor, consent/refusal, Stop, OpenCode, next-command privacy, unpriced cost indicators and Arch install/relaunch.
- Windows: installation, upgrade and integrity checks, model persistence, accessible cost indicators, and actual launcher input and close on the hosted elevated desktop. Active ordinary-user desktop capture/actions and active next-command privacy are unverified.
- macOS is not included. Native Hyprland global shortcuts and Wayland desktop control are not verified; unsupported control is blocked.
- A successfully completed task from a real LLM and actual billed costs have not been verified. This is not a claim that every provider or platform works.

Published files are checked against the exact staging receipts. See the release checksum and verification files for the binaries and build provenance.
