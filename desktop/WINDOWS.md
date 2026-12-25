# Windows desktop port

The official Freefall v0.3.1 upstream provides a Windows x64 MSI. The official MSI is not the customized desktop. The Windows shell candidate is tracked in the [desktop-windows branch](https://github.com/Persik1232155/freefall-UI/tree/desktop-windows). The release is published only after native build, offline consent and process-lifecycle tests, and package verification pass.

The candidate includes or verifies:
- Verify the official MSI SHA-256 and securely extract the signed-off package layout without running the installer; the Windows client and bundled Python brain are separate.
- Launch the owned loopback brain using the upstream ownership handshake and preserve the original terminal consent prompt via Windows ConPTY.
- Implement Windows-owned process and Job Object cleanup, private configuration/export ACLs, environment allowlisting, and Windows-specific diagnostics/shortcuts. Never silently replace consent with an automatic answer.
- A visible Microsoft WebView2 runtime installation when required, using the official Tauri installer mechanism; the bundled bootstrapper signature is verified in CI.
- Automatically search OpenCode configuration, cached model catalogs and a running local OpenCode server. Running the installed OpenCode CLI for model discovery is unavailable on Windows; the model picker still shows all compatible models found in those sources.
- Gate unavailable providers per platform. In the pinned upstream, Codex/ChatGPT account execution is not supported on Windows; the separate OpenAI API provider is unaffected.
- Build the Tauri Windows package on a Windows runner, test the native window, consent/stop lifecycle and export permissions with offline fixtures before publishing.

The [official Windows client](https://github.com/walidboulanouar/freefall/tree/v0.3.1/clients/windows) remains available from the [upstream release](https://github.com/walidboulanouar/freefall/releases/tag/v0.3.1).
