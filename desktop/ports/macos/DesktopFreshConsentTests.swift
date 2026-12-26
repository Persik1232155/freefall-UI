import Foundation
import Darwin
import Testing
@testable import FreefallApp
@testable import FreefallClient
@testable import FreefallCore

@MainActor
struct DesktopFreshConsentTests {
    @Test func matchingRememberedConsentRefusesAndNextRunRequiresFreshApproval() async throws {
        let suite = "run.freefall.desktop.community.test." + UUID().uuidString
        let defaults = try #require(UserDefaults(suiteName: suite))
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("freefall-mac-consent-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        let oldHistory = HistoryStore.enabled
        let oldKeychain = KeychainStore.service
        let oldProfile = BrainProcess.desktopProfile
        HistoryStore.enabled = false
        KeychainStore.service = suite
        BrainProcess.desktopProfile = dir
        defer {
            HistoryStore.enabled = oldHistory
            KeychainStore.service = oldKeychain
            BrainProcess.desktopProfile = oldProfile
            defaults.removePersistentDomain(forName: suite)
            try? FileManager.default.removeItem(at: dir)
        }

        let fd = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        try #require(fd >= 0)
        defer { Darwin.close(fd) }
        var address = sockaddr_in()
        address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = 0
        address.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
        let bound = withUnsafePointer(to: &address) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        try #require(bound == 0)
        try #require(Darwin.listen(fd, 4) == 0)
        try #require(fcntl(fd, F_SETFL, O_NONBLOCK) == 0)
        var size = socklen_t(MemoryLayout<sockaddr_in>.size)
        let named = withUnsafeMutablePointer(to: &address) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                getsockname(fd, $0, &size)
            }
        }
        try #require(named == 0)
        let port = UInt16(bigEndian: address.sin_port)
        try #require(port > 1023)
        let request = DesktopConnection(
            brainURL: "ws://127.0.0.1:\(port)/v1/session",
            ownerToken: String(repeating: "a", count: 64),
            providerSpec: "openai-compatible:synthetic-vision",
            baseURL: "http://127.0.0.1:\(port)/v1",
            text: "Synthetic only, no screen capture",
            mode: "dry-run", privateTarget: "Synthetic QA only", maxWidth: 1280, cursorPalette: "blue")
        try #require(request.valid)
        let recipient = request.recipients(reported: [], decider: nil)
        #expect(recipient == ["the model endpoint at 127.0.0.1"])
        defaults.set("Demo", forKey: "provider")
        defaults.set("synthetic", forKey: "model")
        defaults.set(recipient, forKey: "disclosureRecipients")

        func configured() -> AppState {
            let state = AppState(store: defaults, memory: MemoryStore(directory: dir))
            state.desktopConnection = request
            state.autoStartBrain = false
            state.brainURL = request.brainURL
            state.mode = .dryRun
            state.voiceLocal = true
            state.voiceOn = false
            state.live = false
            state.driveConsent = false
            state.companion.memoryEnabled = false
            state.keyIsSaved = { _ in false }
            state.recordReadiness = { _ in }
            return state
        }

        func expectNoPeer() {
            let peer = Darwin.accept(fd, nil, nil)
            if peer >= 0 { Darwin.close(peer) }
            #expect(peer < 0 && (errno == EAGAIN || errno == EWOULDBLOCK))
        }

        let first = configured()
        #expect(first.shownRecipients == recipient)
        #expect(first.disclosureAccepted)
        #expect(defaults.stringArray(forKey: "disclosureRecipients") == recipient)
        DesktopNativeRun.resetRunConsent(first)
        #expect(!first.disclosureAccepted && first.consent.accepted == nil)
        var firstQuestions = 0
        first.showDisclosure = { firstQuestions += 1 }
        first.pendingText = [PendingText(text: request.text)]
        first.connect()
        #expect(firstQuestions == 1 && first.needsDisclosure && first.status == .off)
        #expect(first.session == nil)
        expectNoPeer()
        first.closeDesktopSession()
        #expect(first.session == nil && first.pendingText.isEmpty && first.status == .off)
        expectNoPeer()

        var prior = Disclosure.Consent()
        prior.accept(recipient)
        defaults.set(prior.stored, forKey: "disclosureRecipients")
        let next = configured()
        #expect(next.disclosureAccepted && next.shownRecipients == recipient)
        DesktopNativeRun.resetRunConsent(next)
        var nextQuestions = 0
        next.showDisclosure = { nextQuestions += 1 }
        next.pendingText = [PendingText(text: request.text)]
        next.connect()
        #expect(nextQuestions == 1 && next.needsDisclosure && next.status == .off && next.session == nil)
        expectNoPeer()
        next.quietSessions = true
        next.acceptDisclosure()
        #expect(next.disclosureAccepted && !next.needsDisclosure && next.session != nil)
        var acceptedPeer: Int32 = -1
        for _ in 0..<150 {
            acceptedPeer = Darwin.accept(fd, nil, nil)
            if acceptedPeer >= 0 { break }
            try await Task.sleep(nanoseconds: 20_000_000)
        }
        #expect(acceptedPeer >= 0, "fresh approval must precede even a synthetic-only loopback connection")
        if acceptedPeer >= 0 { Darwin.close(acceptedPeer) }
        next.closeDesktopSession()
        #expect(next.session == nil && next.pendingText.isEmpty && next.status == .off)
        print("MAC_NATIVE_CONSENT_GATE_TEST prior_matching_recipients=true actual_appstate_refusal_closed=true before_approval_connections=0 next_fresh_disclosure=true synthetic_loopback_after_approval=\(acceptedPeer >= 0) cleanup=true no_real_screen_or_model=true")
    }
}
