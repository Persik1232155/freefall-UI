# macOS desktop port

The official Freefall v0.3.1 upstream provides an Apple Silicon (arm64) DMG for macOS 14 or newer. It is the original Swift application with a bundled Python brain, not the Tauri Linux shell. Freefall Desktop has no verified custom macOS installer. The [desktop-macos branch](https://github.com/Persik1232155/freefall-UI/tree/desktop-macos) contains an adapter and preflight checks for macOS 14+, system WebKit and the signed bundled runtime; the full desktop bridge is not yet verified.

A native macOS build must preserve the original Swift executor and consent/stop handling. A separate Tauri bridge or the native Swift application architecture is required; the headless Swift client does not implement a full interactive GUI. The packaged application identity needs macOS screen recording, accessibility, input monitoring and microphone permissions as applicable. Never auto-approve these permissions or bypass Gatekeeper. Developer ID signing and notarization are distinct from an ad-hoc signature.

Build and test on an Apple Silicon macOS runner. See the [official upstream macOS packaging](https://github.com/walidboulanouar/freefall/blob/v0.3.1/scripts/build_dmg.sh), [upstream app bundle script](https://github.com/walidboulanouar/freefall/blob/v0.3.1/app/scripts/bundle.sh), and [Tauri DMG documentation](https://v2.tauri.app/distribute/dmg/).
