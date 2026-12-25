# Windows desktop port

The official Freefall v0.3.1 upstream provides a Windows x64 MSI. Freefall Desktop 0.5.0 is a **Linux-only shell release**. The official MSI is not the customized desktop, and no Windows shell installer is supplied in this release.

The port must:
- Verify the official MSI SHA-256 and securely extract the signed-off package layout without running the installer; the Windows client and bundled Python brain are separate.
- Launch the owned loopback brain using the upstream ownership handshake and preserve the original terminal consent prompt via Windows ConPTY.
- Implement Windows-owned process and Job Object cleanup, private configuration/export ACLs, environment allowlisting, and Windows-specific diagnostics/shortcuts. Never silently replace consent with an automatic answer.
- Gate unavailable providers per platform. In the pinned upstream, Codex/ChatGPT account execution is not supported on Windows; the separate OpenAI API provider is unaffected.
- Build the Tauri Windows package on a Windows runner, test the native window, consent/stop lifecycle and export permissions with offline fixtures before publishing.

The [official Windows client](https://github.com/walidboulanouar/freefall/tree/v0.3.1/clients/windows) remains available from the [upstream release](https://github.com/walidboulanouar/freefall/releases/tag/v0.3.1).
