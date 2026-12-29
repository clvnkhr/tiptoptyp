"""Exercise the deployment checks with real archives. No install or UI access."""
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from deployment import MINIMUM, check, minimums, version, zstd_prefix


def rejects(call, message):
    try:
        call()
    except ValueError as exc:
        assert message in str(exc), str(exc)
        return
    raise AssertionError(message)


assert version("12.0.1") < version("14.4") == version("14.4.0") < version("14.10")
assert minimums("""
   cmd LC_VERSION_MIN_MACOSX
   version 10.12
   sdk 26.0
   cmd LC_BUILD_VERSION
   platform MACOS
   minos 14.4
   sdk 26.4
   tool LD
   version 1200.0
""") == ["10.12", "14.4"]
rejects(lambda: minimums("cmd LC_UUID\nversion 14.0"), "Missing")
rejects(lambda: minimums("cmd LC_BUILD_VERSION\nplatform IOS\nminos 12.0"), "Unexpected")
rejects(lambda: minimums("cmd LC_VERSION_MIN_IPHONEOS\nversion 12.0"), "Unexpected")
print("PASS macOS commands, SDK and tool versions, missing and non-macOS metadata")

with TemporaryDirectory(prefix="ttt deployment ") as tmp:
    folder = Path(tmp)
    lib = folder / "lib/libzstd.a"
    lib.parent.mkdir()
    (folder / "include").mkdir()
    (folder / "include/zstd.h").touch()
    for cpu, env in (("arm64", "ZSTD_PREFIX"), ("x86_64", "INTEL_ZSTD_PREFIX")):
        objects = []
        for idx, minimum in enumerate(("12.0", MINIMUM, "15.0")):
            file = folder / f"{idx}.o"
            subprocess.run(["xcrun", "clang", "-arch", cpu, f"-mmacosx-version-min={minimum}",
                            "-o", file, "-c", "-x", "c", "-"], text=True, input=f"int symbol{idx} = 1;", check=True)
            objects.append(file)
            subprocess.run(["xcrun", "libtool", "-static", "-o", lib, *objects], check=True)
            with patch.dict(os.environ, {env: str(folder)}):
                if idx == 2:
                    rejects(lambda: zstd_prefix(cpu), "targets macOS 15.0")
                else:
                    assert zstd_prefix(cpu) == folder.resolve()
                    assert version(check(lib, cpu)) == version(minimum)
                    if idx == 0:
                        rejects(lambda: check(lib, cpu, exact=True), "targets macOS 12.0")
                    else:
                        check(lib, cpu, exact=True)
        print("PASS", cpu, "explicit archive, strict executable version and mixed deployment targets")
