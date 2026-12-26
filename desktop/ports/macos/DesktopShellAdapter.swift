import AppKit
import Foundation

@MainActor
final class DesktopShellAdapter {
    enum Action: String, Decodable {
        case status, reviewDraft, openSettings, openHistory, stop
    }

    struct Request: Decodable {
        var action: Action
        var text: String?
    }

    struct Response: Encodable {
        var ok: Bool
        var status: String
        var activity: Bool
        var needsDisclosure: Bool
        var message: String
    }

    private unowned let delegate: AppDelegate
    init(delegate: AppDelegate) { self.delegate = delegate }

    private func snapshot(ok: Bool = true, message: String = "") -> Response {
        let state = delegate.state
        let status: String
        switch state.status {
        case .off: status = "off"
        case .connecting: status = "connecting"
        case .connected: status = "connected"
        case .unreachable: status = "unreachable"
        }
        return Response(ok: ok, status: status,
                        activity: state.menuBarActivity.isActive || state.current != nil,
                        needsDisclosure: state.needsDisclosure,
                        message: message)
    }

    func handle(_ data: Data) -> Response {
        guard data.count <= 64 * 1024,
              let request = try? JSONDecoder().decode(Request.self, from: data) else {
            return snapshot(ok: false, message: "Invalid desktop request.")
        }
        let state = delegate.state
        switch request.action {
        case .status:
            return snapshot()
        case .reviewDraft:
            guard let text = request.text?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else {
                return snapshot(ok: false, message: "Enter a task first.")
            }
            guard state.onboarded else {
                delegate.show("onboarding")
                return snapshot(ok: false, message: "Complete native onboarding first.")
            }
            guard state.current == nil, !state.listening, !state.live,
                  state.status != .connecting, !state.needsDisclosure else {
                return snapshot(ok: false, message: "Finish or stop the current session first.")
            }
            state.draft = text
            delegate.openCommandBox()
            return snapshot(message: "Review and submit in the native Freefall command panel.")
        case .openSettings:
            delegate.show("settings")
            return snapshot()
        case .openHistory:
            delegate.show("history")
            return snapshot()
        case .stop:
            state.stop()
            return snapshot(message: "Native stop requested.")
        }
    }
}
