# macOS verification candidate

The executor preserves upstream Freefall v0.3.1 commit `88520b21c6afdb85ad616d3486ca6cf988a40eeb`, original AppState, ClientSession, consent and stop path. The Tauri shell owns the authenticated local brain and requires separate OpenCode recipient approval before native screen sharing. The pinned timer patch is the only brain behavior modification.

The Apple Silicon verification workflow builds the real native Swift executor, verifies original hash-locked CPython and wheel runtime, checks official signed Node and OpenCode arm64 binaries, and tests private runtime compatibility with synthetic saved, inline and environment credentials. Its synthetic gateway accepts only loopback traffic, and old OpenCode versions must fail the image test before managed 2.6.7 compatibility is accepted. An owner pipe binds the OpenCode service to the desktop process; the native executor uses its original owner pipe and consent window. The packaged app verifies all exact resources, native metadata and WKWebView UI-load from a mounted DMG. This is a verification candidate, not a released or notarized build.

Actual screen recording, Accessibility, user-granted TCC, and an end-to-end live desktop task require a Mac with a user-approved test session. Hosted native tests must not bypass or automatically grant these permissions. No user model credentials or actual desktop capture are used by the CI workflow.

The Intel native source previously compiled, but the pinned original cryptography 51.0.1 dependency has no compatible Intel macOS wheel. Do not substitute an unverified dependency or advertise an Intel installer. The historical cross-build script is only a static Apple Silicon candidate path and is not authority for native execution.
