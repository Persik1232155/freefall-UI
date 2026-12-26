from pathlib import Path
import shutil
import sys
import hashlib
import subprocess

app = Path(sys.argv[1]).resolve()
port = Path(__file__).resolve().parent
src = app / "Sources/FreefallApp"
appearance_patch = port.parents[1] / "core-patches/upstream-macos-ghost-appearance.patch"
if hashlib.sha256(appearance_patch.read_bytes()).hexdigest() != "6f1211defd10e550bbfce995a2cc7b2eb93f9dcc4ff70121ba760a04fbf69c00":
    raise SystemExit("Pinned cursor appearance patch mismatch")
subprocess.run(["git", "-C", str(app.parent), "apply", "--check", str(appearance_patch)], check=True)
subprocess.run(["git", "-C", str(app.parent), "apply", str(appearance_patch)], check=True)

def replace(path, changes):
    text = path.read_text()
    for before, after in changes:
        if text.count(before) != 1:
            raise SystemExit(f"Unexpected pinned source: {path.name}: {before[:60]}")
        text = text.replace(before, after)
    path.write_text(text)

for name in ("DesktopShellAdapter.swift", "DesktopStartupPreflight.swift", "DesktopNativeRun.swift"):
    if (src / name).exists():
        raise SystemExit(f"Refusing to overwrite {name}")
    shutil.copyfile(port / name, src / name)

replace(src / "AppState.swift", [
    ("    let overlay = OverlayController()", "    var desktopConnection: DesktopConnection?\n    let overlay = OverlayController()"),
    ("    func recipients(includeLive: Bool) -> [String] {\n        Disclosure.recipients", "    func recipients(includeLive: Bool) -> [String] {\n        if let desktopConnection { return desktopConnection.recipients(reported: brainReportsSpecs, decider: brainReportsDecider) }\n        return Disclosure.recipients"),
    ("        if let reported = brainReportsDecider { return reported }\n        return Disclosure.deciderSpec", "        if let reported = brainReportsDecider { return reported }\n        if desktopConnection != nil { return nil }\n        return Disclosure.deciderSpec"),
    ("    var brainConfigText: String? {\n        let config", "    var brainConfigText: String? {\n        if desktopConnection != nil { return nil }\n        let config"),
    ("    func brainBaseURL(vendor: String) -> String? {\n        Disclosure.baseURL", "    func brainBaseURL(vendor: String) -> String? {\n        if let desktopConnection { return vendor == desktopConnection.vendor ? desktopConnection.baseURL : nil }\n        return Disclosure.baseURL"),
    ("    var effectiveMode: InputMode {\n        BrainLaunch.effectiveMode", "    var effectiveMode: InputMode {\n        if desktopConnection != nil { return mode == .drive ? .dryRun : mode }\n        return BrainLaunch.effectiveMode"),
    ("            brainNote = brain.running ? nil : externalBrainNote", "            brainNote = desktopConnection != nil || brain.running ? nil : externalBrainNote"),
    ("        if let own = brain.ownerConnection(for: url) {", "        if let desktopConnection {\n            cfg.brainURL = url\n            cfg.ownerToken = desktopConnection.ownerToken\n        } else if let own = brain.ownerConnection(for: url) {"),
    ("        if quietSessions || firstLook {\n            cfg = Self.withoutCapture", "        if let desktopConnection {\n            cfg.capture.maxEdge = desktopConnection.maxWidth\n            cfg.sendsMicrophone = false\n            cfg.speakLive = false\n            cfg.speech = nil\n            cfg.speechKey = { nil }\n            cfg.onDeviceSpeech = nil\n        }\n        if quietSessions || firstLook {\n            cfg = Self.withoutCapture"),
    ("    func recover(after why: String) {\n        guard disclosureAccepted else", "    func recover(after why: String) {\n        if desktopConnection != nil { reconnectAttempt = 0; return }\n        guard disclosureAccepted else"),
    ("    func stop() {\n", "    func closeDesktopSession() {\n        reconnectWork?.cancel()\n        reconnectWork = nil\n        connectionAttempt = UUID()\n        stop()\n        session?.close()\n        session = nil\n        status = .off\n    }\n\n    func stop() {\n"),
])

replace(app / "Sources/FreefallClient/BrainProcess.swift", [
    ("    public var install: BrainLaunch.Install? = BrainProcess.readInstall()", "    public static var desktopProfile: URL?\n    public var install: BrainLaunch.Install? = BrainProcess.readInstall()"),
    ("    public static var defaultLogURL: URL {\n        let dir", "    public static var defaultLogURL: URL {\n        if let desktopProfile { return desktopProfile.appendingPathComponent(\"brain.log\") }\n        let dir"),
    ("    public static var installURL: URL {\n        FileManager.default", "    public static var installURL: URL {\n        if let desktopProfile { return desktopProfile.appendingPathComponent(\"brain.json\") }\n        return FileManager.default"),
])

replace(src / "main.swift", [
    ("let argv = CommandLine.arguments\nlet app = NSApplication.shared", "let argv = CommandLine.arguments\nif argv.contains(\"--desktop-native-test\") {\n    if argv.contains(\"--desktop-permissions-report\") { MainActor.assumeIsolated { DesktopNativeRun.reportNativePermissions() } }\n    exit(DesktopNativeRun.selfTest() ? 0 : 1)\n}\nlet app = NSApplication.shared"),
    ("if let i = argv.firstIndex(of: \"--render-onboarding\")", "if argv.contains(\"--desktop-preflight\") {\n    exit(MainActor.assumeIsolated { DesktopNativeRun.outerBundle().map { DesktopStartupPreflight.allowLaunch(app: $0) } ?? false } ? 0 : 1)\n} else if argv.contains(\"--desktop-native\") {\n    MainActor.assumeIsolated { DesktopNativeRun.run() }\n} else if let i = argv.firstIndex(of: \"--render-onboarding\")"),
])
