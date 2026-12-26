# Windows desktop port

The customized Freefall Desktop 0.5.8 [Windows x64 NSIS EXE](https://github.com/Persik1232155/freefall-UI/releases/download/desktop-v0.5.8-fresh-consent/Freefall-Desktop-0.5.8-windows-x86_64-setup.exe) is published on the same release as Linux. Its exact build source is [`917f2e4`](https://github.com/Persik1232155/freefall-UI/commit/917f2e4978dbeba6f0a0e6024bd09f4cb4a2f78d) and tested product source is [`c3ec081`](https://github.com/Persik1232155/freefall-UI/commit/c3ec08181b1a21c6545613e5b40204ad20aad97f). The original upstream v0.3.1 MSI is separate; no customized MSI is included.

The Windows implementation includes:
- Verify the official MSI SHA-256 and securely extract the signed-off package layout without running the installer; the Windows client and bundled Python brain are separate.
- Launch the owned loopback brain using the upstream ownership handshake and preserve the original terminal consent prompt via Windows ConPTY. The GUI-owned client requires a fresh decision for each task.
- Implement Windows-owned process and Job Object cleanup, private configuration/export ACLs, environment allowlisting, and Windows-specific diagnostics/shortcuts. Never silently replace consent with an automatic answer.
- A visible Microsoft WebView2 runtime installation when required, using the official Tauri installer mechanism; the bundled bootstrapper signature is verified in CI.
- Gate unavailable providers per platform. In the pinned upstream, Codex/ChatGPT account execution is not supported on Windows; the separate OpenAI API provider is unaffected.
- The exact published NSIS installer passed native extracted-package, scoped deterministic action, independent ghost cursor, fresh refusal and repeated Stop/Escape/error tests against synthetic transport. Real model behavior and MSI packaging are not certified. See [verification metadata](https://github.com/Persik1232155/freefall-UI/releases/download/desktop-v0.5.8-fresh-consent/WINDOWS-VERIFICATION.txt).

The [official Windows client](https://github.com/walidboulanouar/freefall/tree/v0.3.1/clients/windows) remains available from the [upstream release](https://github.com/walidboulanouar/freefall/releases/tag/v0.3.1).
