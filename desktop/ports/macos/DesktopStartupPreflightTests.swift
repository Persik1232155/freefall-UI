import Foundation

@main
struct DesktopStartupPreflightTests {
    static func main() throws {
        let files = FileManager.default
        let app = files.temporaryDirectory.appendingPathComponent(UUID().uuidString).appendingPathComponent("Freefall.app")
        defer { try? files.removeItem(at: app.deletingLastPathComponent()) }
        var signatureCalls = 0
        func check(os: Bool = true, arm: Bool = true, webKit: Bool = true, sig: Bool = true) -> DesktopStartupPreflight.Problem? {
            DesktopStartupPreflight.check(appURL: app, supportedOS: os, supportedArchitecture: arm,
                                          hasWebKit: webKit, verifySignature: { _ in signatureCalls += 1; return sig })
        }
        precondition(check(os: false) == .unsupportedOS)
        precondition(check(arm: false) == .unsupportedArchitecture)
        precondition(check(webKit: false) == .missingWebKit)
        precondition(check() == .missingRuntime)
        let executable = app.appendingPathComponent("Contents/Resources/brain/python/bin/python3")
        try files.createDirectory(at: executable.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("fixture".utf8).write(to: executable)
        try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: executable.path)
        precondition(check() == .missingRuntime)
        let module = app.appendingPathComponent("Contents/Resources/brain/python/lib/python3.12/site-packages/freefall/__init__.py")
        try files.createDirectory(at: module.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("fixture".utf8).write(to: module)
        precondition(check(sig: false) == .invalidSignature)
        precondition(check() == nil)
        try files.removeItem(at: executable)
        try files.createSymbolicLink(at: executable, withDestinationURL: URL(fileURLWithPath: "/usr/bin/true"))
        precondition(check() == .missingRuntime)
        precondition(signatureCalls == 2)
        print("Desktop startup preflight tests passed.")
    }
}
