# Desktop session adapter
This Linux x86-64 shell bundles the exact official Freefall 0.3.1 AppImage
(MIT; SHA-256 checked before launch). It does not modify the upstream brain,
input policy, private-window rules, stop monitor or consent gate.

- App startup and engine status never launch Freefall. Start is explicit.
- The desktop launches only an owned local brain on an ephemeral loopback
  port and the matching client using upstream's HMAC owner proof. It uses
  an app-owned config without inherited extra providers, disables unsolicited
  logging/app notes, and keeps upstream's --only-named-hosted rule.
- The chosen model credential is passed in the brain environment only. No
  keys are saved or passed to the GUI transcript. The client sees endpoint
  metadata needed for disclosure, not model credentials.
- The upstream terminal consent prompt is relayed via a private PTY only
  after the owner proof. The user chooses accept or deny; no --yes flag or
  automatic consent is used. Other prompts cannot be answered by the webview.
- Dry run and Guide do not post input. Background requires a specific private
  app; the upstream core's action confirmation policy remains unchanged.
  Full Drive stays unavailable as in the official Linux CLI.
- Stop sends Ctrl+C to this session's PTY. An owned process-only termination
  fallback and the brain's upstream stdin EOF lease avoid leaving the
  assistant behind; no process is killed by name or port.
- Runtime verification: unit tests use only static parser/argument fixtures,
  never screen capture, API calls, or an actual agent run. Real agent behavior
  remains untested in this cloud environment.

## Diagnostics and shortcuts

The reported display session is an environment hint, not permission to
capture. A reserved local port is marked starting, a TCP connection is
reachable, and only the original ownership proof makes it verified. It is
marked disconnected if the owned brain dies during a session. No diagnostic
test contacts a model or starts screen capture.

Both brain output streams are drained without retaining or forwarding raw
engine messages. Recognized failure text maps to bounded, fixed hints such
as PipeWire library, portal, display, port collision, model authentication,
quota or connection problems. These are potential causes, not guarantees.
The live client output is separately available as before; the supplied
credential is redacted in that stream. Stop via a native shortcut calls
the same owned-session interrupt and cleanup path as the regular GUI.
