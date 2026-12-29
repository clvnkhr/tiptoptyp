"""Check deployment metadata before linking static libraries or sealing a bundle."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
MINIMUM = (HERE / "native/macos.version").read_text().strip()


def version(value):
    fields = tuple(int(s) for s in value.split("."))
    if not 2 <= len(fields) <= 3:
        raise ValueError(f"Invalid macOS version {value}")
    return fields + (0,) * (3 - len(fields))


def minimums(report):
    """Read only the minimum from a build command. Ignore the SDK and linker versions."""
    found = []
    field = None
    for line in report.splitlines():
        words = line.split()
        if len(words) < 2:
            continue
        key, value = words[:2]
        if key == "cmd":
            if value.startswith("LC_VERSION_MIN_") and value != "LC_VERSION_MIN_MACOSX":
                raise ValueError(f"Unexpected deployment command {value}")
            field = {"LC_BUILD_VERSION": "minos", "LC_VERSION_MIN_MACOSX": "version"}.get(value)
        elif field and key == "platform" and value not in ("MACOS", "1", "macos"):
            raise ValueError(f"Unexpected deployment platform {value}")
        elif field == key:
            found.append(value)
            field = None
    if not found:
        raise ValueError("Missing macOS deployment information")
    return found


def check(path, cpu, *, exact=False):
    path = Path(path)
    args = (["/usr/bin/otool", "-arch", cpu, "-l", path] if path.suffix == ".a"
            else ["/usr/bin/vtool", "-arch", cpu, "-show-build", path])
    try:
        text = subprocess.check_output(args, text=True, stderr=subprocess.PIPE)
        actual = max(minimums(text), key=version)
    except (ValueError, subprocess.CalledProcessError) as exc:
        raise ValueError(f"Cannot verify the {cpu} macOS target of {path}") from exc
    if version(actual) > version(MINIMUM) or exact and version(actual) != version(MINIMUM):
        raise ValueError(f"{path} ({cpu}) targets macOS {actual}. The app targets macOS {MINIMUM}.")
    return actual


def build_source(source, dest, cpu):
    source = Path(source).resolve(strict=True)
    builder = HERE / "native/build-zstd.sh"
    key = hashlib.sha256(builder.read_bytes())
    for path in sorted(source.rglob("*")):
        if path.suffix in (".c", ".h", ".inc") and path.is_file():
            key.update(str(path.relative_to(source)).encode())
            key.update(hashlib.sha256(path.read_bytes()).digest())
    stamp = dest / "source.sha256"
    if (stamp.is_file() and stamp.read_text() == key.hexdigest()
            and all((dest / p).is_file() for p in ("lib/libzstd.a", "include/zstd.h", "include/zstd_errors.h"))):
        return
    subprocess.run(["sh", builder, source, dest, cpu, MINIMUM], stdout=sys.stderr, check=True)
    check(dest / "lib/libzstd.a", cpu, exact=True)
    stamp.write_text(key.hexdigest())


def zstd_prefix(cpu):
    """Respect explicit builds. Never replace a Homebrew or user-owned library."""
    intel = cpu == "x86_64"
    var = "INTEL_ZSTD_PREFIX" if intel else "ZSTD_PREFIX"
    requested = os.environ.get(var)
    local = HERE / f"out/zstd-{cpu}-{MINIMUM}"
    source = (os.environ.get("INTEL_ZSTD_SRC") if intel else None) or os.environ.get("ZSTD_SRC")
    if requested:
        candidates = [Path(requested)]
    elif source:
        build_source(source, local, cpu)
        candidates = [local]
    elif intel:
        candidates = [local, HERE / "out/intel-zstd"]
    else:
        cellar = Path("/opt/homebrew/Cellar/zstd")
        candidates = [local, Path("/opt/homebrew/opt/zstd"), *sorted(cellar.glob("*"), reverse=True)]
    errors = []
    for prefix in dict.fromkeys(p.resolve() for p in candidates):
        archive = prefix / "lib/libzstd.a"
        if not archive.is_file() or not (prefix / "include/zstd.h").is_file():
            errors.append(f"Missing Zstandard headers or archive under {prefix}")
            continue
        try:
            check(archive, cpu)
            return prefix
        except ValueError as exc:
            errors.append(str(exc))
    raise ValueError("\n".join([*errors, f"Set {var} to a compatible installation or set ZSTD_SRC "
                               "to the lib directory from a Zstandard source distribution."]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--zstd", choices=("arm64", "x86_64"))
    parser.add_argument("--check", nargs=2, metavar=("BINARY", "CPU"))
    args = parser.parse_args()
    try:
        if args.zstd:
            print(zstd_prefix(args.zstd))
        elif args.check:
            print(*args.check, "macOS", check(*args.check, exact=True))
        else:
            parser.error("Expected --zstd or --check")
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        raise SystemExit(str(exc)) from exc
