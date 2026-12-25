import AppKit
import Foundation
import WebKit

enum DesktopStartupPreflight {
    enum Problem: String, Equatable {
        case unsupportedOS = "This version needs macOS 14 or newer. Use System Settings > General > Software Update if your Mac supports it."
        case unsupportedArchitecture = "The bundled runtime does not match this Mac's processor. Reinstall the correct Apple silicon or Intel build."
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

    static func matchingRuntime(_ app: Bundle) -> Bool {
        let py = app.bundleURL.appendingPathComponent("Contents/Resources/brain/python/bin/python3").resolvingSymlinksInPath()
        guard let handle = try? FileHandle(forReadingFrom: py) else { return false }
        defer { try? handle.close() }
        guard let data = try? handle.read(upToCount: 8), data.count == 8 else { return false }
        let b = [UInt8](data)
        guard Array(b.prefix(4)) == [0xcf,0xfa,0xed,0xfe] else { return false }
        let cpu = UInt32(b[4]) | UInt32(b[5]) << 8 | UInt32(b[6]) << 16 | UInt32(b[7]) << 24
        #if arch(arm64)
        return cpu == 0x0100000c
        #elseif arch(x86_64)
        return cpu == 0x01000007
        #else
        return false
        #endif
    }

    @MainActor
    static func allowLaunch(app: Bundle = .main) -> Bool {
        let supported = ProcessInfo.processInfo.isOperatingSystemAtLeast(
            OperatingSystemVersion(majorVersion: 14, minorVersion: 0, patchVersion: 0))
        let checkResult = check(appURL: app.bundleURL, supportedOS: supported,
                                supportedArchitecture: true, hasWebKit: NSClassFromString(NSStringFromClass(WKWebView.self)) != nil,
                                verifySignature: verifySignature)
        guard let problem = checkResult ?? (matchingRuntime(app) ? nil : .unsupportedArchitecture) else { return true }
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
