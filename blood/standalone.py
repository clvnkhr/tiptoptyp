"""Produce a relocatable, locally signed macOS bundle without installing it."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tempfile

from preview_app import ROOT, OUTPUT, icon
from deployment import MINIMUM, check as check_target

TARGET = "aarch64-apple-darwin"
INTEL = "x86_64-apple-darwin"
JAVA_INTEL = "toolchain/cache/OpenJDK25U-jre_x64_mac_hotspot_25.0.5.1_2.tar.gz"
JAVA_INTEL_SHA256 = "fac7e81bba96b45cfc3381dbc8bbca6ffd129e3e30aed70493245b61dde7d639"
TOOLS = ("typst", "tinymist", "tectonic", "texlab", "badness", "tex-fmt")
IDENTITY = "io.github.clvnkhr.tiptoptyp.blood"
DOCUMENTS = (
    ("Typst document", "Editor", "typ typst"),
    ("LaTeX document", "Editor", "tex latex ltx sty cls dtx"),
    ("BibTeX bibliography", "Editor", "bib bibtex"),
    ("Text document", "Editor", "txt md markdown mdown json toml yaml yml xml html css js ts rs py sh"),
    ("PDF document", "Viewer", "pdf"),
    ("Image", "Viewer", "png jpeg jpg gif webp tiff tif bmp heic svg ico avif"),
)
# Only distributable inputs. A local workspace may contain private profiles,
# undo checkpoints, downloads, tool caches or fixture credentials.
FILES = ("LICENSE", "blood/ZSTD-LICENSE", "THIRD_PARTY_NOTICES", "docs/ui-snapshots/theme-fixture.typ",
         "src/compiler/markdown.typ", "src/overleaf_bridge.js", "toolchain/manifest.tsv",
         "blood/services/harper.mjs", "blood/services/overleaf.mjs",
         "blood/services/ltex.sh", "blood/services/ltex-lazy-19.0.0.jar", "blood/services/biber.sh",
         "blood/services/package.json", "blood/services/package-lock.json")
PROJECT_DATA = ("assets/fonts", "assets/handwriting", "assets/dictionaries", "assets/icons",
                "manual-tests/templates", "blood/resources", "resources/github-cli")
TOOL_DATA = ("toolchain/ltex", "toolchain/licenses", "toolchain/provenance", "toolchain/pdfium-notices")


def project_files():
    paths = subprocess.check_output(["git", "ls-files", "-z", "--", *PROJECT_DATA], cwd=ROOT).decode().split("\0")
    for directory in PROJECT_DATA:
        if not any(path.startswith(directory + "/") for path in paths):
            raise ValueError(f"Missing project resources in {directory}")
    return [path for path in paths if path and not path.endswith("-holdout.bin")]


def digest(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def copy(source, target):
    if source.is_symlink() or not source.is_file():
        raise ValueError(f"Expected regular resource at {source}")
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)
    target.chmod(0o755 if source.stat().st_mode & 0o111 else 0o644)


def copy_tree(folder, output, *, omit=()):
    if not folder.is_dir() or folder.is_symlink():
        raise ValueError(f"Expected directory at {folder}")
    for child in sorted(folder.iterdir()):
        if child.name.startswith(".") or child in omit:
            continue
        if child.is_dir():
            copy_tree(child, output / child.name, omit=omit)
        else:
            copy(child, output / child.name)


def node_binary(explicit, cpu="arm64"):
    node = explicit or Path(subprocess.check_output(["node", "-p", "process.execPath"], text=True).strip())
    node = node.resolve(strict=True)
    validate_native(node, cpu)
    version = subprocess.check_output([node, "--version"], text=True).strip()
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", version) or int(version.split(".")[0][1:]) < 22:
        raise ValueError("Pass --node with a self-contained Node.js 22 or newer")
    return node


def validate_native(path, cpu="arm64", *, exact=False):
    subprocess.run(["/usr/bin/lipo", path, "-verify_arch", cpu], check=True)
    check_target(path, cpu, exact=exact)
    libraries = subprocess.check_output(["/usr/bin/otool", "-arch", cpu, "-L", path], text=True).splitlines()
    for line in libraries[1:]:
        name = line.strip().split(" (compatibility")[0]
        if name.startswith(("/usr/lib/", "/System/Library/")):
            continue
        if path.name == "libpdfium.dylib" and name.endswith("/libpdfium.dylib"):
            continue
        raise ValueError(f"{path.name} requires {name}. Use a self-contained executable. For Node.js pass --node PATH.")


def sign(code):
    subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", code], check=True,
                   stdout=subprocess.DEVNULL)


def intel_helpers(resources, node):
    # A host-only build can have a compressed manifest for arm64 alone.
    # The x86_64 tools are the pinned, already prepared target binaries.
    if digest(ROOT / JAVA_INTEL) != JAVA_INTEL_SHA256:
        raise ValueError("Incorrect Intel Java archive")
    copy(ROOT / JAVA_INTEL, resources / JAVA_INTEL)
    for tool in (*TOOLS, "libpdfium.dylib", "node"):
        relative = (Path("toolchain/pdfium-targets") / INTEL / tool if tool == "libpdfium.dylib"
                    else Path("toolchain/bin") / f"{tool}-{INTEL}")
        file = resources / relative
        copy(node if tool == "node" else ROOT / relative, file)
        validate_native(file, "x86_64")
        sign(file)
    copy(node.parent.parent / "LICENSE", resources / "toolchain/licenses/node-intel-LICENSE")


def helpers(resources, node):
    # Unpack at build time. macOS can seal and validate each executable in
    # place, with no download, writable executable cache or first-launch wait.
    source = ROOT / "toolchain/payloads" / TARGET
    records = {}
    for line in (source / "manifest.tsv").read_text().splitlines():
        name, size, checksum = line.split("\t")
        if name in records or name not in (*TOOLS, "libpdfium.dylib"):
            raise ValueError("Unexpected payload name")
        records[name] = (int(size), checksum)
    binaries = resources / "toolchain/bin"
    binaries.mkdir(parents=True)
    for name in (*TOOLS, "libpdfium.dylib"):
        file = resources / "toolchain/pdfium-targets" / TARGET / name if name == "libpdfium.dylib" else binaries / f"{name}-{TARGET}"
        file.parent.mkdir(parents=True, exist_ok=True)
        with file.open("xb") as stream:
            subprocess.run(["zstd", "-dqc", source / (name + ".zst")], check=True, stdout=stream)
        if records[name] != (file.stat().st_size, digest(file)):
            raise ValueError(f"Invalid packaged payload for {name}")
        file.chmod(0o755)
        validate_native(file)
        sign(file)
    dest = binaries / f"node-{TARGET}"
    copy(node, dest)
    copy(node.parent.parent / "LICENSE", resources / "toolchain/licenses/node-LICENSE")
    sign(dest)
    service = Path("blood/services")
    packages = json.loads((ROOT / service / "package-lock.json").read_text())["packages"]
    for name, expected in packages.items():
        if not name:
            continue
        if not re.fullmatch(r"node_modules/[a-zA-Z0-9_.-]+", name):
            raise ValueError("Unexpected dependency path")
        folder = ROOT / service / name
        if json.loads((folder / "package.json").read_text())["version"] != expected["version"]:
            raise ValueError(f"Run make services for {name}")
        omit = ()
        if name == "node_modules/harper.js":
            # harper.mjs imports the file-backed full engine. Leave the
            # alternative entry points and their payloads out of the bundle.
            dist = folder / "dist"
            omit = (dist / "harper_wasm_slim_bg.wasm", *dist.glob("slimBinary.*"),
                    *dist.glob("*Inlined.*"))
        target = resources / service / name
        copy_tree(folder, target, omit=omit)
        if name == "node_modules/harper.js" and not (target / "dist/harper_wasm_bg.wasm").is_file():
            raise ValueError("Missing full Harper module. Run make services.")


def metadata():
    info = plistlib.loads((ROOT / "packaging/macos-search.plist").read_bytes())
    info.update(CFBundleName="Tiptoptyp", CFBundleDisplayName="Tiptoptyp", CFBundleExecutable="ttt",
                CFBundlePackageType="APPL", CFBundleIdentifier=IDENTITY, CFBundleIconFile="Tiptoptyp.icns",
                CFBundleVersion="1", CFBundleShortVersionString="0.1.0", LSMinimumSystemVersion=MINIMUM,
                LSApplicationCategoryType="public.app-category.developer-tools", NSHighResolutionCapable=True,
                TTTStandalone=True, CFBundleDocumentTypes=[
                    dict(CFBundleTypeName=name, CFBundleTypeExtensions=ext.split(),
                         CFBundleTypeRole=role, LSHandlerRank="Alternate") for name, role, ext in DOCUMENTS])
    return plistlib.dumps(info)


def verify(app, universal):
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "--deep", app], check=True)
    exe = app / "Contents/MacOS/ttt"
    env = {"HOME": os.environ["HOME"], "PATH": "/usr/bin:/bin:/usr/sbin:/sbin"}
    subprocess.run([exe, "--check-runtime"], cwd="/", env=env, check=True, timeout=45)
    for cpu, target in ([("arm64", TARGET), ("x86_64", INTEL)] if universal else [("arm64", TARGET)]):
        check_target(exe, cpu, exact=True)
        result = subprocess.check_output(["/usr/bin/arch", "-" + cpu, exe, "--check-toolchain"],
                                         cwd="/", env=env, text=True, timeout=45)
        tools = dict(line.split(None, 1) for line in result.splitlines())
        for item in TOOLS:
            expected = app / "Contents/Resources/toolchain/bin" / f"{item}-{target}"
            if not expected.samefile(tools[item]):
                raise ValueError(f"{item} was resolved outside the bundle")


def bundle(binary, node, output, intel=None, intel_node=None):
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    validate_native(binary, exact=True)
    with tempfile.TemporaryDirectory(dir=output) as directory:
        stage = Path(directory)
        app = stage / "Tiptoptyp.app"
        contents = app / "Contents"
        resources = contents / "Resources"
        resources.mkdir(parents=True)
        executable = contents / "MacOS/ttt"
        if intel:
            validate_native(intel, "x86_64", exact=True)
            executable.parent.mkdir()
            subprocess.run(["/usr/bin/lipo", "-create", binary, intel, "-output", executable], check=True)
        else:
            copy(binary, executable)
        icon(resources / "Tiptoptyp.icns", stage, "tiptoptyp")
        (contents / "Info.plist").write_bytes(metadata())
        for path in (*FILES, *project_files()):
            copy(ROOT / path, resources / path)
        for path in TOOL_DATA:
            copy_tree(ROOT / path, resources / path)
        helpers(resources, node_binary(node))
        if intel:
            intel_helpers(resources, node_binary(intel_node, "x86_64"))
        tree = {str(file.relative_to(resources)): [file.stat().st_size, digest(file)]
                for file in sorted(resources.rglob("*")) if file.is_file()}
        manifest = resources / "runtime.json"
        manifest.write_text(json.dumps(tree, sort_keys=True, separators=(",", ":")))
        tag = hashlib.sha256((digest(executable) + digest(manifest)).encode() + metadata()).hexdigest()[:12]
        title = "Tiptoptyp Universal" if intel else "Tiptoptyp"
        destination = output / f"{title} {tag}.app"
        if destination.is_symlink():
            raise ValueError("Refusing to follow a bundle link")
        if not destination.exists():
            sign(app)
            verify(app, bool(intel))
            app.rename(destination)
        verify(destination, bool(intel))
        print(destination)
        return destination


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/ttt")
    parser.add_argument("--node", type=Path, help="Standalone Node executable with its distribution LICENSE")
    parser.add_argument("--output", type=Path, default=OUTPUT / "standalone")
    parser.add_argument("--intel-binary", type=Path)
    parser.add_argument("--intel-node", type=Path)
    opts = parser.parse_args()
    if bool(opts.intel_binary) != bool(opts.intel_node):
        parser.error("Pass --intel-binary and --intel-node together")
    bundle(opts.binary, opts.node, opts.output, opts.intel_binary, opts.intel_node)
