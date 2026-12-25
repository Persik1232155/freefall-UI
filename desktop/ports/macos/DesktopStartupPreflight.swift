import AppKit
import Foundation
import WebKit

enum DesktopStartupPreflight {
    enum Problem: String, Equatable {
        case unsupportedOS = "This version needs macOS 14 or newer. Use System Settings > General > Software Update if your Mac supports it."
        case unsupportedArchitecture = "This version is built for Apple silicon. It does not support Intel Macs."
        case missingWebKit = "The system WebKit runtime is unavailable. Use Apple's Software Update or macOS support tools. Freefall cannot install WebKit separately."
        case missingRuntime = "Freefall's bundled runtime is incomplete. Reinstall Freefall Desktop from a verified release; no system Python is required."
        case invalidSignature = "Freefall's app signature or bundled resources could not be verified. Reinstall from a verified Freefall Desktop release."
    }

    static func check(
        appURL: URL,
        supportedOS: Bool,
        supportedArchitecture: Bool,
        hasWebKit: Bool,
        verifySignature: (URL) -> Bool
    ) -> Problem? {
        guard supportedOS else { return .unsupportedOS }
        guard supportedArchitecture else { return .unsupportedArchitecture }
        guard hasWebKit else { return .missingWebKit }
        let files = FileManager.default
        let runtime = appURL.appendingPathComponent("Contents/Resources/brain/python", isDirectory: true)
        let code = runtime.appendingPathComponent("bin/python3").resolvingSymlinksInPath()
        let root = appURL.resolvingSymlinksInPath().path
        let runtimePath = runtime.resolvingSymlinksInPath().path
        var directory: ObjCBool = false
        guard runtimePath.hasPrefix(root + "/"), code.path.hasPrefix(runtimePath + "/"),
              files.fileExists(atPath: code.path, isDirectory: &directory), !directory.boolValue,
              files.isExecutableFile(atPath: code.path) else { return .missingRuntime }
        let library = runtime.appendingPathComponent("lib", isDirectory: true)
        guard let versions = try? files.contentsOfDirectory(at: library, includingPropertiesForKeys: nil),
              versions.contains(where: { version in
                  let entry = version.appendingPathComponent("site-packages/freefall/__init__.py").resolvingSymlinksInPath()
                  var directory: ObjCBool = false
                  return version.lastPathComponent.hasPrefix("python3.") &&
                      entry.path.hasPrefix(runtimePath + "/") &&
                      files.fileExists(atPath: entry.path, isDirectory: &directory) && !directory.boolValue
              }) else { return .missingRuntime }
        guard verifySignature(appURL) else { return .invalidSignature }
        return nil
    }

    static func verifySignature(_ appURL: URL) -> Bool {
        let verify = Process()
        verify.executableURL = URL(fileURLWithPath: "/usr/bin/codesign")
        verify.arguments = ["--verify", "--strict", "--deep", "--all-architectures", appURL.path]
        verify.standardInput = FileHandle.nullDevice
        verify.standardOutput = FileHandle.nullDevice
        verify.standardError = FileHandle.nullDevice
        do { try verify.run() } catch { return false }
        verify.waitUntilExit()
        return verify.terminationStatus == 0
    }

    @MainActor
    static func allowLaunch(app: Bundle = .main) -> Bool {
        #if arch(arm64)
        let arm = true
        #else
        let arm = false
        #endif
        let supported = ProcessInfo.processInfo.isOperatingSystemAtLeast(
            OperatingSystemVersion(majorVersion: 14, minorVersion: 0, patchVersion: 0))
        guard let problem = check(appURL: app.bundleURL, supportedOS: supported,
                                  supportedArchitecture: arm, hasWebKit: NSClassFromString(NSStringFromClass(WKWebView.self)) != nil,
                                  verifySignature: verifySignature) else { return true }
        NSApplication.shared.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.alertStyle = .critical
        alert.messageText = "Freefall cannot start"
        alert.informativeText = problem.rawValue
        alert.addButton(withTitle: "Quit")
        alert.runModal()
        return false
    }
}
