# Desktop session adapter
Linux and Windows bundle a SHA-256-verified derivative of Freefall v0.3.1.
Narrow timer, visual-only observer and fresh desktop consent patches preserve
original input policy, private-window rules and stop monitor. macOS uses the
separate Swift executor.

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
  automatic consent is used. Each GUI-owned task asks anew; remembered approval
  cannot unlock a desktop task. Other prompts cannot be answered by the webview.
- Dry run and Guide do not post input. Background requires a specific private
  app; the upstream core's action confirmation policy remains unchanged.
  Full Drive stays unavailable as in the official Linux CLI.
- Stop sends Ctrl+C to this session's PTY. An owned process-only termination
  fallback and the brain's upstream stdin EOF lease avoid leaving the
  assistant behind; no process is killed by name or port.
- Runtime verification includes static parser and argument tests and actual
  packaged Linux and Windows scoped controls, consent and Stop tests against
  synthetic model transport. See release evidence; not blanket real-model certification.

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
