"""Prepare the verified Blood packages for a local macOS UI build.

The dependency store is read-only. Blood requires every package in the ui
namespace to come from one workspace. Preserve its package paths and FFI
declarations, omitting upstream test-only dependencies absent from our lock.
"""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import mac_tools
OUT = ROOT / "out" / "mac-ui"
CACHE = Path(os.environ.get("BLOOD_PKG_CACHE", Path(os.environ.get(
    "XDG_CACHE_HOME", Path.home() / ".cache")) / "blood/v1/pkgs"))
PATCHES = (("pkg/ui/mac/shell_mac.m", ROOT / "patches/ui-clear.patch"),
           ("pkg/ui/mac/shell_mac.m", ROOT / "patches/ui-events.patch"),
           ("pkg/ui/host/abi.blood", ROOT / "patches/ui-events-host.patch"),
           ("pkg/ui/mac/shell_mac.m", ROOT / "patches/ui-native-scroll.patch"),
           ("pkg/ui/host/abi.blood", ROOT / "patches/ui-scroll-host.patch"),
           ("pkg/ui/mac/shell_mac.m", ROOT / "patches/ui-soft-blur.patch"),
           ("pkg/ui/host/abi.blood", ROOT / "patches/ui-backdrop-host.patch"),
           ("pkg/ui/package.blood", ROOT / "patches/ui-print-framework.patch"),
           ("pkg/ui/host/abi.blood", ROOT / "patches/ui-print-host.patch"),
           ("pkg/ui/mac/shell_mac.m", ROOT / "patches/ui-print.patch"),
           ("pkg/ui/window/shell.blood", ROOT / "patches/ui-native-image.patch"),
           ("pkg/ui/terminal/render.blood", ROOT / "patches/terminal-glyphs.patch"))


def write(path, data):
    if not path.exists() or path.read_bytes() != data:
        path.write_bytes(data)


def dependencies(lock, toolchain):
    packages = re.findall(r'hash: "blake3:([0-9a-f]{64})"\s+path: "(pkg/[\w/]+)"', lock)
    if len(packages) != lock.count("LockedDep {") or not any(folder == "pkg/ui" for _, folder in packages):
        raise ValueError("Unexpected Blood lock format")
    if set(re.findall(r'ref: "refs/tags/v([^"]+)"', lock)) != {toolchain}:
        raise ValueError("Update the Blood packages to match the compiler pin")
    version = lock.encode() + toolchain.encode() + b"".join(p.read_bytes() for _, p in PATCHES) + Path(__file__).read_bytes()
    stamp = OUT / ".sources"
    if stamp.exists() and stamp.read_bytes() == version:
        return
    with tempfile.TemporaryDirectory(dir=OUT) as temporary:
        base = Path(temporary)
        for key, folder in sorted(packages, key=lambda item: item[1]):
            source, dest = CACHE / key, base / folder
            manifest_text = (source / "package.blood").read_text()
            ignore = None if "Batch {" in manifest_text else shutil.ignore_patterns("*_tests.blood")
            shutil.copytree(source, dest, copy_function=shutil.copyfile, ignore=ignore)
            dest.chmod(0o755)
            manifest = dest / "package.blood"
            text = re.sub(r"^    test_deps: (?:\[[^\n]*\]|\[\n(?:        [^\n]*\n)*    \])\n",
                          "", manifest_text, flags=re.MULTILINE)
            # Upstream test batches need packages absent from the app's lock.
            # Retain the standalone macOS renderer probes for local verification.
            batch = ('        Batch { name: "tests", marks: [.Test, .Leaf], '
                     'include: ["pkg/ui/mac_smoke_tests.blood"] }\n') if folder == "pkg/ui" else ""
            text = re.sub(r'^        Batch { name: "tests",.*\n', batch, text, flags=re.MULTILINE)
            manifest.write_text(text)
        for relative, diff in PATCHES:
            target = base / relative
            target.parent.chmod(0o755)
            with diff.open() as patch:
                subprocess.run(["/usr/bin/patch", "-s", "-F", "0", target], stdin=patch, check=True)
        # Replace only this generated workspace, never a compiler cache entry.
        if (OUT / "pkg").exists():
            (OUT / "pkg").rename(base / "previous")
        (base / "pkg").rename(OUT / "pkg")
    members = ["app", *[folder for _, folder in packages]]
    workspace = f'Workspace {{ toolchain: "{toolchain}", members: {json.dumps(members)} }}\n'
    write(OUT / "workspace.blood", workspace.encode())
    write(stamp, version)


def prepare():
    app = OUT / "app"
    (app / "native").mkdir(parents=True, exist_ok=True)
    manifest = (ROOT / "package.blood").read_text()
    pin = re.search(r'^    toolchain: "([0-9]+[.][0-9]+[.][0-9]+)"\n', manifest, re.MULTILINE)
    if not pin:
        raise ValueError("Expected a Blood compiler pin in package.blood")
    dependencies((ROOT / "package.lock").read_text(), pin[1])
    manifest = manifest[:pin.start()] + manifest[pin.end():]
    # Grants and callback approvals apply to external edges only. Local
    # workspace members have their own caps and keep each Dep's caps.
    manifest = manifest.replace(",source:.Blood", "").replace(',allow_callbacks:["blood_ui_live_relayout_cb"]', "")
    manifest = re.sub(r"    grants: \[\n.*?    \]\n", "", manifest, flags=re.DOTALL)
    write(app / "package.blood", manifest.encode())
    for folder, pattern in [(Path(), "*.blood"), (Path("native"), "*")]:
        inputs = {f.name for f in (ROOT / folder).glob(pattern) if f.is_file()}
        for name in inputs - {"package.blood"}:
            write(app / folder / name, (ROOT / folder / name).read_bytes())
        for stale in (app / folder).glob(pattern):
            if stale.is_file() and stale.name not in inputs and stale.name != "tool_set.h":
                stale.unlink()
    # The build selects a fixed set of helper binaries at compile time.
    prefix = mac_tools.OUT.relative_to(ROOT.parent).as_posix()
    write(app / "native/tool_set.h", f'#define TT_TOOL_SET "{prefix}/" TT_CPU "/"\n'.encode())


if __name__ == "__main__":
    prepare()
