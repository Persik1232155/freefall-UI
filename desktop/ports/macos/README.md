# macOS desktop port

The native executor is built from upstream Freefall v0.3.1 commit `88520b21c6afdb85ad616d3486ca6cf988a40eeb`. The desktop sidecar retains the original AppState, ClientSession, consent and stop path. The Tauri shell owns an authenticated loopback brain for each task. The pinned timer patch is the only brain behavior modification.

The macOS workflow compiles the executor and Tauri shell on Intel and Apple silicon. The Apple silicon package stages the original hash-locked CPython and wheel runtime; Intel is a source compile/test fixture only because the pinned cryptography 51.0.1 dependency has no compatible macOS Intel wheel.

Artifacts from this workflow are ad-hoc signed CI candidates, not notarized releases. The package checks its app and runtime integrity and verifies the mounted app's local UI startup without starting a task, screen capture, or model request. No separate runtime installation is needed for an intact supported package. Actual user-granted Screen Recording and Accessibility are still required for tasks; the app never changes or bypasses those permissions.

The independent cross-build workflow can stage the actual Apple silicon app on an Intel macOS runner. It installs the original ARM64 hash-locked wheels into the bundled target runtime, checks target dependency metadata and Mach-O architecture without executing any ARM code, and signs and verifies a mounted DMG. Cross-built candidates remain explicitly untested on Apple silicon; the native ARM64 workflow is authoritative for runtime and WKWebView startup verification.
