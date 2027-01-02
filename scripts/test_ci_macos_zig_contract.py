"""Fail early when the pinned Zig toolchain cannot link the macOS SDK."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts/check-macos-zig.sh"


class MacosZigPreflight(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="ttt zig sdk ")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.scratch = self.root / "scratch space"
        self.scratch.mkdir()
        self.receipt = self.root / "zig.json"
        self.environment = os.environ | {
            "PATH": str(self.bin) + os.pathsep + os.environ["PATH"],
            "TMPDIR": str(self.scratch),
            "DEVELOPER_DIR": "/fake/Xcode 26.3/Contents/Developer",
            "TTT_ZIG_TEST_RECEIPT": str(self.receipt),
        }
        self.write_tool("sw_vers", 'print("macOS test fixture")')
        self.write_tool("xcode-select", 'import os; print(os.environ["DEVELOPER_DIR"])')
        self.write_tool("xcrun", """import os, sys
if os.environ.get("TTT_ZIG_TEST_SDK_FAILURE"):
    sys.exit(23)
print("/fake/MacOSX26.2.sdk" if sys.argv[-1] == "--show-sdk-path" else "26.2")
""")
        self.write_tool("zig", """import json, os
from pathlib import Path
import sys
if sys.argv[1:] == ["version"]:
    print("0.15.2")
    sys.exit(0)
directory = Path(sys.argv[sys.argv.index("--build-file") + 1]).parent
Path(os.environ["TTT_ZIG_TEST_RECEIPT"]).write_text(json.dumps({
    "arguments": sys.argv[1:],
    "directory": str(directory),
    "developer_dir": os.environ.get("DEVELOPER_DIR"),
    "inputs": sorted(p.name for p in directory.glob("*.zig")),
}))
if not os.environ.get("TTT_ZIG_NO_EXECUTION"):
    print("Zig libc link check passed")
sys.exit(int(os.environ.get("TTT_ZIG_TEST_BUILD_FAILURE", "0")))
""")

    def write_tool(self, name, code):
        path = self.bin / name
        path.write_text("#!" + sys.executable + "\n" + code + "\n")
        path.chmod(0o755)

    def run_preflight(self):
        return subprocess.run(["sh", str(SCRIPT)], env=self.environment,
                              capture_output=True, text=True, check=False)

    def test_builds_and_runs_a_libc_linked_executable_with_uncached_paths(self):
        result = self.run_preflight()
        self.assertEqual(result.returncode, 0, result.stderr)
        receipt = json.loads(self.receipt.read_text())
        directory = Path(receipt["directory"])
        self.assertEqual(receipt["arguments"], [
            "build", "--build-file", str(directory / "build.zig"),
            "--cache-dir", str(directory / "local-cache"),
            "--global-cache-dir", str(directory / "global-cache"), "--summary", "all",
        ])
        self.assertEqual(directory.parent.resolve(), self.scratch.resolve())
        self.assertFalse(directory.exists(), "temporary build/cache must be removed")
        self.assertEqual(receipt["developer_dir"], self.environment["DEVELOPER_DIR"])
        self.assertEqual(receipt["inputs"], ["build.zig", "main.zig"])
        self.assertIn("/fake/MacOSX26.2.sdk", result.stdout)
        self.assertIn("0.15.2", result.stdout)

    def test_link_failure_is_fatal_and_cleans_only_its_temporary_build(self):
        preserved = self.scratch / "preserved"
        preserved.write_text("other build")
        self.environment["TTT_ZIG_TEST_BUILD_FAILURE"] = "19"
        result = self.run_preflight()
        self.assertEqual(result.returncode, 19)
        receipt = json.loads(self.receipt.read_text())
        self.assertFalse(Path(receipt["directory"]).exists())
        self.assertEqual(preserved.read_text(), "other build")

    def test_missing_sdk_fails_before_building(self):
        self.environment["TTT_ZIG_TEST_SDK_FAILURE"] = "1"
        result = self.run_preflight()
        self.assertEqual(result.returncode, 23)
        self.assertFalse(self.receipt.exists())
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_successful_compilation_without_executing_libc_is_a_failure(self):
        self.environment["TTT_ZIG_NO_EXECUTION"] = "1"
        result = self.run_preflight()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("libc", result.stderr)


if __name__ == "__main__":
    unittest.main()
