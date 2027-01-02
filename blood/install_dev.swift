// Build-time installer only. The editor never links or executes this file.
import AppKit
import Darwin

private let files = FileManager.default
#if INSTALLER_TEST
private let identifier = "io.github.clvnkhr.tiptoptyp.installer-test"
private let quitTimeout = 3.0
#else
private let identifier = "io.github.clvnkhr.tiptoptyp.blood.dev"
private let quitTimeout = 60.0
#endif

private struct InstallError: Error, CustomStringConvertible {
    let description: String
    init(_ reason: String) { description = reason }
}

private func run(_ command: String, _ arguments: [String]) throws {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: command)
    process.arguments = arguments
    try process.run()
    process.waitUntilExit()
    if process.terminationStatus != 0 { throw InstallError("\(command) failed.") }
}

// Don't use Bundle(url:) here. The bundle cache can retain the old metadata
// across a swap. Never replace a symlink, a release build or another app.
private func identity(_ app: URL) throws -> UInt64? {
    var info = stat()
    if lstat(app.path, &info) != 0 {
        if errno == ENOENT { return nil }
        throw InstallError("Cannot inspect \(app.path).")
    }
    guard info.st_mode & S_IFMT == S_IFDIR,
          let data = try? Data(contentsOf: app.appendingPathComponent("Contents/Info.plist")),
          let properties = try PropertyListSerialization.propertyList(from: data, format:nil) as? [String:Any],
          properties["CFBundleIdentifier"] as? String == identifier,
          properties["CFBundleExecutable"] as? String == "ttt",
          properties["TTTDevelopmentBuild"] as? String != nil
    else { throw InstallError("Refusing to replace an unrecognized bundle at \(app.path).") }
    return info.st_ino
}

private func running(_ app: URL) -> [NSRunningApplication] {
    NSRunningApplication.runningApplications(withBundleIdentifier: identifier).filter {
        $0.bundleURL?.resolvingSymlinksInPath().path == app.resolvingSymlinksInPath().path && !$0.isTerminated
    }
}

private func install(_ source: URL, in folder: URL) throws {
    let app = folder.appendingPathComponent("Tiptoptyp Dev.app")
    guard try identity(source) != nil else { throw InstallError("Missing Dev build.") }
    let old = try identity(app)
    let verify = ["--verify", "--deep", "--strict"]
    // The signed executable seals the resources. Avoid interrupting a session
    // when another build produced the identical verified bundle.
    if old != nil, files.contentsEqual(atPath: source.appendingPathComponent("Contents/MacOS/ttt").path,
                                      andPath: app.appendingPathComponent("Contents/MacOS/ttt").path),
       (try? run("/usr/bin/codesign", verify + [app.path])) != nil {
        print("Already current at \(app.path)")
        return
    }

    // Stage on the destination volume before asking any window to close.
    let staging = folder.appendingPathComponent(".tiptoptyp-dev-\(UUID().uuidString)")
    try files.createDirectory(at: staging, withIntermediateDirectories:false, attributes:[.posixPermissions:0o700])
    defer { try? files.removeItem(at:staging) }
    let staged = staging.appendingPathComponent(app.lastPathComponent)
    try run("/usr/bin/ditto", [source.path, staged.path])
    try run("/usr/bin/codesign", verify + [staged.path])

    let sessions = running(app)
    if !sessions.isEmpty {
        print("Waiting for Tiptoptyp Dev to quit. Resolve any save prompts in the app.")
        for session in sessions { session.terminate() }
        let deadline = ProcessInfo.processInfo.systemUptime + quitTimeout
        while sessions.contains(where: { !$0.isTerminated }) && ProcessInfo.processInfo.systemUptime < deadline {
            RunLoop.current.run(until: Date(timeIntervalSinceNow:0.1))
        }
    }
    guard sessions.allSatisfy({ $0.isTerminated }), running(app).isEmpty, try identity(app) == old else {
        throw InstallError("Dev is still running or changed during installation. The installed copy was left in place.")
    }
    let flags = UInt32(old == nil ? RENAME_EXCL : RENAME_SWAP)
    guard renamex_np(staged.path, app.path, flags) == 0 else {
        throw InstallError("Could not install Dev at \(app.path): \(String(cString:strerror(errno)))")
    }
    print("Installed \(app.path)")
    if !sessions.isEmpty {
        try run("/usr/bin/open", ["-g", "-n", app.path])
    }
}

do {
    guard CommandLine.arguments.count == 3 else { throw InstallError("Expected a Dev bundle and Applications directory.") }
    try install(URL(fileURLWithPath:CommandLine.arguments[1]), in:URL(fileURLWithPath:CommandLine.arguments[2]))
} catch {
    FileHandle.standardError.write(Data("Dev installation failed. \(error)\n".utf8))
    exit(1)
}
