"""Install, relaunch and cancel with windowless test apps under a private directory."""
from pathlib import Path
import plistlib
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
APP = "Tiptoptyp Dev.app"
FIXTURE = r'''
import AppKit
let root = Bundle.main.bundleURL.deletingLastPathComponent()
func flag(_ name: String) -> URL { root.appendingPathComponent(name) }
final class Delegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ n: Notification) {
        try! String(getpid()).write(to: flag("pid"), atomically: true, encoding: .utf8)
        Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in
            if FileManager.default.fileExists(atPath: flag("done").path) { NSApp.terminate(nil) }
        }
    }
    func applicationShouldTerminate(_ app: NSApplication) -> NSApplication.TerminateReply {
        if FileManager.default.fileExists(atPath: flag("hold").path) {
            try! Data().write(to: flag("cancel"))
            return .terminateCancel
        }
        try? FileManager.default.removeItem(at: flag("pid"))
        return .terminateNow
    }
}
let app = NSApplication.shared
let delegate = Delegate()
app.setActivationPolicy(.accessory)
app.delegate = delegate
app.run()
'''


def wait(condition):
    end = time.monotonic() + 12
    while not condition():
        if time.monotonic() >= end:
            raise AssertionError("Timed out waiting for test app")
        time.sleep(0.1)


def main(folder):
    compiler = ["xcrun", "swiftc", "-module-cache-path", str(ROOT / "out/swift-modules")]
    installer = folder / "install"
    subprocess.run([*compiler, "-D", "INSTALLER_TEST", ROOT / "install_dev.swift", "-o", installer], check=True)
    swift = folder / "fixture.swift"
    swift.write_text(FIXTURE)
    source = folder / "Source.app"
    binary = source / "Contents/MacOS/ttt"
    binary.parent.mkdir(parents=True)
    subprocess.run([*compiler, swift, "-o", binary], check=True)
    target = folder / APP

    def sign(tag):
        info = dict(CFBundleIdentifier="io.github.clvnkhr.tiptoptyp.installer-test", CFBundleExecutable="ttt",
                    CFBundlePackageType="APPL", TTTDevelopmentBuild=tag, LSUIElement=True)
        (source / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
        subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", source], check=True)

    def install(success=True):
        result = subprocess.run([installer, source, folder], capture_output=True, text=True, timeout=20)
        assert (result.returncode == 0) == success, result

    sign("first")
    target.symlink_to(source)
    install(False)
    assert target.is_symlink()
    target.unlink()
    target.mkdir()
    install(False)
    target.rmdir()
    install()
    original = target.stat().st_ino
    pid = folder / "pid"
    assert not pid.exists()
    subprocess.run(["open", "-gn", target], check=True)
    try:
        wait(pid.exists)
        before = pid.read_text()
        install()
        assert target.stat().st_ino == original and pid.read_text() == before
        sign("second")
        hold = folder / "hold"
        hold.touch()
        # Damaged updates must fail before requesting a quit.
        damaged = source / "Contents/extra"
        damaged.write_bytes(b"unsealed")
        install(False)
        assert not (folder / "cancel").exists() and pid.read_text() == before and target.stat().st_ino == original
        damaged.unlink()
        install(False)
        assert (folder / "cancel").exists() and pid.read_text() == before and target.stat().st_ino == original
        hold.unlink()
        install()
        wait(lambda: pid.exists() and pid.read_text() != before)
        assert target.stat().st_ino != original
        assert plistlib.loads((target / "Contents/Info.plist").read_bytes())["TTTDevelopmentBuild"] == "second"
        assert not list(folder.glob(".tiptoptyp-dev-*"))
    finally:
        (folder / "hold").unlink(missing_ok=True)
        (folder / "done").touch()
        wait(lambda: not pid.exists())
    print("PASS first install, protected targets, unchanged build, damaged update, cancelled Quit and normal restart")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        main(Path(tmp).resolve())
