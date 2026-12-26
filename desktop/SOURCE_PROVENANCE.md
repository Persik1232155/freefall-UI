# Source provenance

The [Freefall Desktop 0.5.8 release](https://github.com/Persik1232155/freefall-UI/releases/tag/desktop-v0.5.8-fresh-consent) contains Linux x86-64 AppImage and Arch/CachyOS packages, and a Windows x86-64 NSIS EXE. The default branch reconciles these separately verified platform implementations and the macOS source candidate. It is not a new binary release; a native build of the combined source has not independently inherited release certification.

| Platform | Exact published build source | Verification |
| --- | --- | --- |
| Linux x86_64 | [a2dcdbbd2774f3554827726cd74b85bc0cad952e](https://github.com/Persik1232155/freefall-UI/commit/a2dcdbbd2774f3554827726cd74b85bc0cad952e) | [Native/package run](https://github.com/Persik1232155/freefall-UI/actions/runs/51902940405), [publication run](https://github.com/Persik1232155/freefall-UI/actions/runs/51904833439) |
| Windows x86_64 | [917f2e4978dbeba6f0a0e6024bd09f4cb4a2f78d](https://github.com/Persik1232155/freefall-UI/commit/917f2e4978dbeba6f0a0e6024bd09f4cb4a2f78d); exact product [c3ec08181b1a21c6545613e5b40204ad20aad97f](https://github.com/Persik1232155/freefall-UI/commit/c3ec08181b1a21c6545613e5b40204ad20aad97f) | [Native/package run](https://github.com/Persik1232155/freefall-UI/actions/runs/51903555026), [fresh consent native proof](https://github.com/Persik1232155/freefall-UI/actions/runs/51899457424), [exact public transfer](https://github.com/Persik1232155/freefall-UI/actions/runs/51907228324) |
| macOS arm64 | Integrated source candidate; [prior platform source](https://github.com/Persik1232155/freefall-UI/commit/2b93edec1202869ad97c20586b4b2d4da4e229e1) | No native packaged release asserted. |

The Windows package job's exact native and package stages passed; only the later draft metadata update failed after the native verification proof was uploaded. The final separate public transfer downloaded and independently verified all staged asset hashes, the exact proof and original Linux asset set before publication. The release tag points to the exact Linux build source; the Windows build source is recorded separately above. The release ships independent platform checksums and verification metadata.

## Native implementation

The original upstream commit remains [88520b21c6afdb85ad616d3486ca6cf988a40eeb](https://github.com/walidboulanouar/freefall/commit/88520b21c6afdb85ad616d3486ca6cf988a40eeb). The repository retains its inherited source. Linux and Windows packaged native clients use the reviewed patches in `core-patches/`, including:

| Patch | SHA-256 |
| --- | --- |
| `upstream-no-time-limit.patch` | `78e954c5a5ab084f900990597c459eeaf43274da5607acd8d3d4ad1dabe197d6` |
| `upstream-ghost-client.patch` | `2603c509aa9976cc85dbe51ad4b0a7d631ebd11d6ac6a43132012ba0bb05f597` |
| `upstream-fresh-consent.patch` | `b7e869a41530ac922804fed31ccd2cc0cdeedf76fac2e88301fe204f8ec5c1c8` |
| `upstream-macos-ghost-appearance.patch` (macOS source candidate only) | `6f1211defd10e550bbfce995a2cc7b2eb93f9dcc4ff70121ba760a04fbf69c00` |

The Rust entry point selects the native modules at compile time. Windows retains its owned process, ACL, native ConPTY and no-activate cursor logic; Linux retains its independent X11 input-region, window geometry and capture boundaries; macOS uses the native Swift executor and its own per-task disclosure. The common UI uses platform-specific recipient scope, screenshot settings and cursor palette only where relevant. Common package scripts regenerate and verify the companion resource manifests from the pinned platform distributions. These shared source integrations require native same-tree verification before new packages are certified.

Verification workflows are manual, read-only and restricted to their verification branches. No staging, release creation, asset transfer, tag movement or publication workflow is part of the reconciliation.

## Verification limits

The published native fixtures used synthetic model transport for consent, scoped controls, independent virtual cursor, cancellation and repeated task lifecycle. Actual Linux model testing remains incomplete (3 exact passes out of 12 completed cases in the previous baseline); Windows real-model certification is not asserted. MSI and macOS builds are not included. No model or screen capture begins simply by opening the shell.
