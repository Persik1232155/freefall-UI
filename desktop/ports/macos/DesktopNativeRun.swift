import AppKit
import Foundation
import FreefallClient
import FreefallCore

struct DesktopConnection: Decodable {
    let brainURL: String
    let ownerToken: String
    let providerSpec: String
    let baseURL: String?
    let text: String
    let mode: String
    let privateTarget: String?
    let maxWidth: Int
    let cursorPalette: String?

    var vendor: String { String(providerSpec.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false).first ?? "") }

    var nativeTarget: String? {
        guard let raw = privateTarget else { return nil }
        if raw.hasPrefix("pid:") { return String(raw.dropFirst(4)) }
        return raw
    }

    var valid: Bool {
        guard let brain = URLComponents(string: brainURL),
              brain.scheme == "ws", brain.host == "127.0.0.1",
              (1024...65535).contains(brain.port ?? 0), brain.path == "/v1/session",
              brain.user == nil, brain.password == nil, brain.query == nil, brain.fragment == nil,
              ownerToken.utf8.count == 64, ownerToken.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }),
              !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              text.utf8.count <= 65536, !text.contains("\0"),
              ["dry-run", "guide", "background"].contains(mode),
              (320...7680).contains(maxWidth),
              cursorPalette.map({ ["blue", "fern", "iris", "slate"].contains($0) }) ?? true else { return false }
        let target = privateTarget?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard target.utf8.count <= 256, !target.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
              mode != "background" || !target.isEmpty else { return false }
        if target.hasPrefix("pid:") && (Int32(target.dropFirst(4)) ?? 0) <= 0 { return false }
        let parts = providerSpec.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false)
        guard parts.count == 2, ["openai","chatgpt","anthropic","deepseek","gemini","openrouter","ollama","lmstudio","vllm","vercel","openai-compatible"].contains(vendor),
              parts[1].utf8.count <= (vendor == "openai-compatible" ? 321 : 200), !parts[1].isEmpty || vendor == "chatgpt",
              parts[1].utf8.allSatisfy({ (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0) || "-_.:/@+".utf8.contains($0) }) else { return false }
        if let raw = baseURL {
            guard raw.utf8.count <= 512,
                  let url = URLComponents(string: raw), let host = url.host, !host.isEmpty,
                  url.user == nil, url.password == nil, url.query == nil, url.fragment == nil,
                  url.scheme == "https" || (url.scheme == "http" && Disclosure.isLoopback(host: host.trimmingCharacters(in: CharacterSet(charactersIn: ".[]")))) else { return false }
        } else if vendor != "chatgpt" { return false }
        return true
    }

    func recipients(reported: [String], decider: String?) -> [String] {
        let endpoint: (String) -> String? = { $0 == vendor ? baseURL : nil }
        var result = Disclosure.recipients(provider: "Demo", liveProvider: nil, openAIKey: false,
                                           voiceLocal: true, decider: decider,
                                           brainSpecs: [providerSpec] + reported, baseURL: endpoint)
        if ["ollama","lmstudio","vllm","openai-compatible"].contains(vendor),
           Disclosure.recipient(spec: providerSpec, baseURL: endpoint) == nil,
           let raw = baseURL, let host = URLComponents(string: raw)?.host {
            let name = "the model endpoint at \(host)"
            if !result.contains(name) { result.append(name) }
        }
        return result
    }
}

private struct DesktopNativeEvent: Encodable {
    let type: String
    let value: String
}

final class DesktopNativeRun: NSObject, NSApplicationDelegate {
    private let request: DesktopConnection
    private var state: AppState?
    private var timer: Timer?
    private var statusItem: NSStatusItem?
    private var hotkey: Hotkey?
    private var lastState = ""
    private var lastAnswer = ""
    private var modalOpen = false
    private var finished = false
    private var steps = Set<String>()

    init(request: DesktopConnection) { self.request = request }

    private func emit(_ type: String, _ value: String) {
        guard let bytes = try? JSONEncoder().encode(DesktopNativeEvent(type:type,value:String(decoding:value.utf8.prefix(8192),as:UTF8.self))) else { return }
        FileHandle.standardOutput.write(bytes + Data([10]))
    }

    private func status(_ value: String) {
        guard value != lastState else { return }
        lastState = value
        emit("state", value)
    }

    static func outerBundle() -> Bundle? {
        let url = Bundle.main.bundleURL.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        guard url.pathExtension == "app", let bundle = Bundle(url: url), bundle.bundleIdentifier == "run.freefall.desktop.community" else { return nil }
        return bundle
    }

    static func receive() -> DesktopConnection? {
        var data = Data()
        let input = FileHandle.standardInput
        while data.count <= 524288 {
            guard let chunk = try? input.read(upToCount: 4096), !chunk.isEmpty else { return nil }
            if let end = chunk.firstIndex(of: 10) {
                guard end == chunk.index(before: chunk.endIndex) else { return nil }
                data.append(chunk.prefix(upTo: end))
                guard data.count <= 524288,
                      let request = try? JSONDecoder().decode(DesktopConnection.self, from: data), request.valid else { return nil }
                return request
            }
            data.append(chunk)
        }
        return nil
    }

    @MainActor static func run() -> Never {
        guard let bundle = outerBundle(), DesktopStartupPreflight.allowLaunch(app: bundle),
              let request = receive() else { exit(1) }
        DesktopCursorAppearance.palette = request.cursorPalette ?? "blue"
        let app = NSApplication.shared
        let delegate = DesktopNativeRun(request: request)
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
        exit(0)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Freefall Desktop/Executor")
        do { try FileManager.default.createDirectory(at: support, withIntermediateDirectories: true) } catch { emit("error","Could not prepare Freefall's private desktop state."); finish(1); return }
        guard let defaults = UserDefaults(suiteName: "run.freefall.desktop.community.executor") else { finish(1); return }
        AppState.store = defaults
        AppState.memoryDirectory = support
        HistoryStore.enabled = false
        KeychainStore.service = "run.freefall.desktop.community.executor"
        BrainProcess.desktopProfile = support
        SecureFieldMask.manualStateFile = support.appendingPathComponent("manual-accessibility.json")
        SecureFieldMask.restoreAfterCrash()

        DispatchQueue.global().async { [weak self] in
            _ = FileHandle.standardInput.availableData
            DispatchQueue.main.async { self?.finish(130) }
        }

        if let problem = InputReadiness.blocking(PermissionsModel.current, for: .typed) {
            NSApp.activate(ignoringOtherApps: true)
            let alert = NSAlert()
            alert.messageText = problem.short
            alert.informativeText = problem.full
            alert.addButton(withTitle: "Open System Settings")
            alert.addButton(withTitle: "Cancel")
            if alert.runModal() == .alertFirstButtonReturn {
                PermissionsModel.open(problem.id == "screen-recording" ? "Privacy_ScreenCapture" : "Privacy_Accessibility")
            }
            emit("error",problem.full)
            finish(1)
            return
        }

        let s = AppState.shared
        state = s
        s.desktopConnection = request
        s.recordReadiness = { _ in }
        s.brainKeys = { _ in [:] }
        s.savedKeyAccounts = { [] }
        s.keyIsSaved = { _ in false }
        s.autoStartBrain = false
        s.brainURL = request.brainURL
        s.driveConsent = false
        s.mode = InputMode(rawValue: request.mode) ?? .dryRun
        s.confirmRisky = true
        s.captureMode = request.privateTarget == nil ? .screen : .app
        s.privateApp = request.nativeTarget ?? ""
        s.letModelSeeFreefall = false
        s.hidePasswordManagers = true
        s.voiceLocal = true
        s.voiceOn = false
        s.live = false
        s.companion.memoryEnabled = false
        Self.resetRunConsent(s)
        s.showDisclosure = { [weak self] in DispatchQueue.main.async { self?.disclose() } }
        s.overlay.model.visible = true
        s.overlay.show()
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        item.button?.title = "Freefall"
        item.button?.image = StatusIcon.image(running: false)
        let menu = NSMenu()
        let stop = NSMenuItem(title: "Stop Freefall", action: #selector(stopNative), keyEquivalent: "")
        stop.target = self
        menu.addItem(stop)
        item.menu = menu
        statusItem = item
        if let shortcut = s.companion.stop {
            hotkey = Hotkey(id: 2, keyCode: UInt32(shortcut.keyCode), modifiers: shortcut.carbonModifiers,
                            down: { [weak self] in self?.finish(130) }, up: {})
        }
        timer = Timer.scheduledTimer(withTimeInterval: 0.10, repeats: true) { [weak self] _ in self?.poll() }
        status("starting")
        s.ask(request.text)
    }

    private func disclose() {
        guard let state, !finished, state.needsDisclosure, !modalOpen else { return }
        status("awaiting-consent")
        modalOpen = true
        NSApp.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.messageText = "Before Freefall starts"
        let scope = request.privateTarget.map { "App to share: \($0)" } ?? "Entire screen"
        alert.informativeText = state.disclosureText + "\n\n" + scope + (state.disclosureNewLine.map { "\n" + $0 } ?? "")
        alert.addButton(withTitle: "I understand")
        alert.addButton(withTitle: "Cancel")
        let answer = alert.runModal()
        modalOpen = false
        guard !finished else { return }
        if answer == .alertFirstButtonReturn { status("starting"); state.acceptDisclosure() }
        else { finish(130) }
    }

    private func poll() {
        guard let state, !finished else { return }
        if state.session?.stopped == true { finish(130); return }
        if state.needsDisclosure { status("awaiting-consent") }
        else if state.status == .connected { status("running") }
        else if case .unreachable(let message) = state.status { emit("error",message); finish(1); return }
        let button = statusItem?.button
        button?.title = state.status == .connected ? state.menuBarTitle : "Freefall"
        button?.toolTip = state.status == .connected ? state.sendingText : "Not sharing the screen"
        button?.image = StatusIcon.image(running: state.status == .connected)
        if let task = state.tasks.first {
            for step in task.steps where steps.insert(step.id).inserted { emit("output",step.text) }
            if let answer = state.answer, answer != lastAnswer { lastAnswer = answer; emit("output", answer) }
            if task.state == "done" { finish(0); return }
            if task.state == "stopped" { finish(130); return }
        }
        if state.answerIsProblem, state.status != .connected, let answer = state.answer { emit("error",answer); finish(1) }
    }

    @objc private func stopNative() { finish(130) }

    private func cleanup() {
        timer?.invalidate()
        timer = nil
        state?.closeDesktopSession()
        state?.overlay.hide()
        if let item = statusItem { NSStatusBar.system.removeStatusItem(item) }
        statusItem = nil
        hotkey = nil
        SecureFieldMask.restoreManualAccessibility()
    }

    private func finish(_ code: Int32) {
        guard !finished else { return }
        finished = true
        if modalOpen { NSApp.abortModal() }
        cleanup()
        emit("result",String(code))
        exit(code)
    }

    func applicationWillTerminate(_ notification: Notification) {
        if !finished { finished = true; cleanup() }
    }

    static func resetRunConsent(_ state: AppState) {
        state.consent = Disclosure.Consent()
    }

    @MainActor static func reportNativePermissions() {
        let p = PermissionsModel.current
        let problem = InputReadiness.blocking(p, for: .typed)
        let receipt: [String: Any] = ["screenRecording": p.screenRecording, "accessibility": p.accessibility,
                                      "screenFramesSeen": p.screenFramesSeen, "blocking": problem?.id ?? "none",
                                      "liveTaskExecuted": false, "permissionRequestIssued": false]
        if let data = try? JSONSerialization.data(withJSONObject: receipt, options: [.sortedKeys]),
           let text = String(data: data, encoding: .utf8) { print("MAC_MOUNTED_EXECUTOR_TCC " + text) }
    }

    static func selfTest() -> Bool {
        let input = """
        {"brainURL":"ws://127.0.0.1:8123/v1/session","ownerToken":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","providerSpec":"openai-compatible:org/vision","baseURL":"https://example.test/v1","text":"Review","mode":"background","privateTarget":"Example","maxWidth":1280}
        """
        guard let valid = try? JSONDecoder().decode(DesktopConnection.self, from: Data(input.utf8)), valid.valid,
              valid.recipients(reported:[],decider:nil).contains(where: { $0.contains("example.test") }) else { return false }
        let bad = input.replacingOccurrences(of:"Example\"",with:"\"")
        guard let invalid = try? JSONDecoder().decode(DesktopConnection.self, from: Data(bad.utf8)), !invalid.valid else { return false }
        let process = input.replacingOccurrences(of:"Example\"",with:"pid:1234\"")
        guard let pid = try? JSONDecoder().decode(DesktopConnection.self, from: Data(process.utf8)), pid.valid, pid.nativeTarget == "1234" else { return false }
        let invalidProcess = process.replacingOccurrences(of:"pid:1234",with:"pid:0")
        guard let badPID = try? JSONDecoder().decode(DesktopConnection.self, from: Data(invalidProcess.utf8)), !badPID.valid else { return false }
        let token = input.replacingOccurrences(of:valid.ownerToken,with:"not-a-token")
        guard let invalidToken = try? JSONDecoder().decode(DesktopConnection.self, from: Data(token.utf8)), !invalidToken.valid else { return false }
        let remote = input.replacingOccurrences(of:"127.0.0.1",with:"example.test")
        guard let invalidRemote = try? JSONDecoder().decode(DesktopConnection.self, from: Data(remote.utf8)), !invalidRemote.valid else { return false }
        return true
    }
}
