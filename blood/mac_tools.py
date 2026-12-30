"""Prepare pinned Blood-only helpers without replacing the shared Rust toolchain."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile

from deployment import check as check_target

HERE = Path(__file__).resolve().parent
LOCK = (HERE / "mac-tools.json").read_bytes()
PINS = json.loads(LOCK)
# A development preview can outlive a subsequent build with different pins.
SET = hashlib.sha256(LOCK).hexdigest()[:16]
OUT = HERE / "out/tools" / SET
CACHE = HERE / "out/tool-archives"
BINARIES = {"pdfium": "libpdfium.dylib", "badness": "badness", "tex-fmt": "tex-fmt", "node": "node/bin/node"}
TRIPLES = {"arm64": "aarch64-apple-darwin", "x86_64": "x86_64-apple-darwin"}


def verify(file, expected):
    if file.is_symlink() or not file.is_file():
        raise ValueError(f"Missing or invalid helper file {file}")
    with file.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
            raise ValueError(f"SHA-256 mismatch for {file}")


def download(pin, cache, offline):
    url = pin["url"]
    if not url.startswith(("https://github.com/", "https://nodejs.org/dist/")):
        raise ValueError("Unexpected helper release host")
    name = url.split("/")[-1]
    if not re.fullmatch(r"[\w.-]+[.](?:tar[.]gz|tgz)", name):
        raise ValueError("Unexpected archive name")
    folder = cache / pin["sha256"]
    archive = folder / name
    if archive.exists():
        verify(archive, pin["sha256"])
    else:
        if offline:
            raise FileNotFoundError(f"Missing cached release {archive}")
        folder.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=folder) as tmp:
            candidate = Path(tmp) / name
            subprocess.run(["/usr/bin/curl", "-q", "--proto", "=https", "--fail", "--location",
                            "--silent", "--show-error", "--retry", "2", "--max-time", "180",
                            "--max-filesize", "83886080", "--output", candidate, url], check=True)
            verify(candidate, pin["sha256"])
            candidate.replace(archive)
    return archive


def unpack(tool, archive, folder):
    # Extract only regular files to destinations chosen here, never archive paths.
    node = archive.name.removesuffix(".tar.gz")
    members = {"badness": "./badness", "tex-fmt": "tex-fmt", "pdfium": "lib/libpdfium.dylib",
               "node": node + "/bin/node"}
    binary = BINARIES[tool]
    wanted = {members[tool]: binary}
    if tool == "node":
        wanted[node + "/LICENSE"] = "node/LICENSE"
    if tool == "pdfium":
        wanted["LICENSE"] = "pdfium-notices/LICENSE"
    seen = set()
    with tarfile.open(archive, mode="r|gz") as tar:
        for entry in tar:
            target = wanted.get(entry.name)
            if tool == "pdfium" and re.fullmatch(r"licenses/[A-Za-z0-9][\w.-]+", entry.name):
                target = "pdfium-notices/" + entry.name
            if not target:
                continue
            limit = (192 if target == binary else 16) * 1024**2
            if not entry.isfile() or not 0 < entry.size <= limit or target in seen:
                raise ValueError(f"Invalid entry {entry.name} in {archive}")
            seen.add(target)
            dest = folder / target
            dest.parent.mkdir(exist_ok=True, parents=True)
            with tar.extractfile(entry) as source, dest.open("xb") as output:
                shutil.copyfileobj(source, output)
            if target == binary:
                dest.chmod(0o755)
    if not set(wanted.values()) <= seen or tool == "pdfium" and "pdfium-notices/licenses/pdfium.txt" not in seen:
        raise ValueError(f"Incomplete release archive {archive}")


def verify_tools(folder, cpu):
    for tool, path in BINARIES.items():
        file = folder / path
        verify(file, PINS[tool][cpu]["binary_sha256"])
        if not file.stat().st_mode & 0o111:
            raise ValueError(f"Helper is not executable {file}")
    for license_file in ("node/LICENSE", "pdfium-notices/LICENSE", "pdfium-notices/licenses/pdfium.txt"):
        if not (folder / license_file).is_file():
            raise ValueError(f"Missing {license_file}")


def prepare(cpu, *, offline=False):
    folder = OUT / cpu
    if folder.exists():
        verify_tools(folder, cpu)
        return folder
    OUT.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=OUT) as tmp:
        stage = Path(tmp) / cpu
        for tool, path in BINARIES.items():
            archive = download(PINS[tool][cpu], CACHE, offline)
            unpack(tool, archive, stage)
            check_target(stage / path, cpu)
        verify_tools(stage, cpu)
        stage.rename(folder)
    return folder


def manifest(original):
    """Keep the standalone manifest aligned with the tools that actually ship."""
    for line in original.splitlines():
        if not line.strip() or line.startswith("#"):
            yield line
            continue
        tool, target, asset, version, name, sha = line.split()
        if target not in TRIPLES.values():
            continue
        if tool in PINS:
            pin = PINS[tool]
            release = pin["arm64" if target == TRIPLES["arm64"] else "x86_64"]
            version, name, sha = pin["version"], release["url"].split("/")[-1], release["sha256"]
        yield " ".join((tool, target, asset, version, name, sha))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cpu", choices=TRIPLES)
    parser.add_argument("--offline", action="store_true")
    args = parser.parse_args()
    print(prepare(args.cpu, offline=args.offline))
