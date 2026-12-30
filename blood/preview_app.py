"""Build a local, ad-hoc signed playground without replacing an open copy."""
import argparse
import hashlib
import json
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tempfile

from deployment import MINIMUM, check as check_target

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / ".tiptoptyp"
APP = "Tiptoptyp Preview"


def icon(target, directory, prefix="tiptoptyp-dev"):
    iconset = directory / "Preview.iconset"
    iconset.mkdir()
    for pt in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            px = pt * scale
            source = "512@2x" if px == 1024 else str(max(32, px))
            png = ROOT / "assets/icons" / f"{prefix}-{source}.png"
            suffix = "@2x" if scale == 2 else ""
            output = iconset / f"icon_{pt}x{pt}{suffix}.png"
            if px == 16:
                subprocess.run(["/usr/bin/sips", "-Z", "16", png, "--out", output], check=True, stdout=subprocess.DEVNULL)
            else:
                shutil.copyfile(png, output)
    subprocess.run(["/usr/bin/iconutil", "-c", "icns", iconset, "-o", target], check=True)


def seed(home, *, repository=False, demo=False):
    # Never re-seed an existing playground, even if the user moved files.
    if home.exists():
        return
    home.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=home.parent) as tmp:
        project = Path(tmp) / "play"
        documents = project / "Playground"
        documents.mkdir(parents=True)
        (project / "profile").mkdir()
        shutil.copyfile(ROOT / "docs/ui-snapshots/theme-fixture.typ", documents / "Playground.typ")
        shutil.copyfile(ROOT / "manual-tests/tex-preview.tex", documents / "Example.tex")
        folder = home / "Playground"
        active = str(folder / "Playground.typ")
        (documents / "Notes.typ").write_text("= Notes\n\nA place for a second calculation.\n")
        (documents / "Draft.typ").write_text("= Draft\n\n$ E(t) <= E(0) $\n")
        tabs = [active, str(folder / "Notes.typ"), str(folder / "Draft.typ")]
        layouts = [{"workspace": str(folder), "documents": tabs, "active_file": active, "preview_file": active}]
        settings = {"interface_theme": "System", "preview_preference": "Interactive",
                    "light_theme": {"source": "builtin", "value": "ocean-light"},
                    "dark_theme": {"source": "builtin", "value": "forest-dark"}}
        if demo:
            # The preview can demonstrate refraction on caret moves. Pointer
            # trails always require an explicit choice, just as in the app.
            settings["light_theme"]["value"] = "blood-light"
            settings["dark_theme"]["value"] = "blood-dark"
            settings["editor_effects"] = {"cursor_input": "Caret", "cursor_afterburner": True, "cursor_trail": "Wake"}
        if repository:
            from sample_repository import NAME, create_example, git_environment
            git = create_example(project, git_environment(project))
            # seed() publishes by renaming the entire temporary directory.
            git("remote", "set-url", "origin", home / "remote.git")
            settings["recent_workspaces"] = [str(home / NAME)]
        profile = {"tiptoptyp.settings.v1": json.dumps(settings), "tiptoptyp.document_windows": json.dumps(layouts)}
        (project / "profile/app.ron").write_text(json.dumps(profile))
        project.rename(home)


def update_link(target):
    """Publish only verified previews. Keep previous bundles and profiles in place."""
    latest = target.with_name(f"{APP}.app")
    try:
        latest.symlink_to(target.name, target_is_directory=True)
    except FileExistsError:
        if not latest.is_symlink() or not re.fullmatch(rf"{APP} [0-9a-f]{{12}}\.app", str(latest.readlink())):
            print("Keeping existing file at", latest)
            return None
        if latest.readlink() != Path(target.name):
            with tempfile.TemporaryDirectory(dir=target.parent) as tmp:
                link = Path(tmp) / latest.name
                link.symlink_to(target.name, target_is_directory=True)
                link.replace(latest)
    return latest


def bundle(binary):
    check_target(binary, "arm64", exact=True)
    tag = hashlib.sha256(binary.read_bytes()).hexdigest()[:12]
    target = OUTPUT / f"{APP} {tag}.app"
    home = OUTPUT / "blood" / f"preview-{tag}"
    seed(home, repository=True, demo=True)
    if not target.exists():
        with tempfile.TemporaryDirectory(dir=OUTPUT) as tmp:
            bundle = Path(tmp) / target.name
            contents = bundle / "Contents"
            (contents / "MacOS").mkdir(parents=True)
            (contents / "Resources").mkdir()
            shutil.copy2(binary, contents / "MacOS" / APP)
            icon(contents / "Resources/Preview.icns", Path(tmp))
            info = {"CFBundleExecutable": APP, "CFBundleDisplayName": target.stem, "CFBundleName": APP,
                    "CFBundleIdentifier": f"io.github.clvnkhr.tiptoptyp.blood.preview.{tag}",
                    "CFBundlePackageType": "APPL", "CFBundleIconFile": "Preview.icns",
                    "CFBundleShortVersionString": "0.1", "CFBundleVersion": "1",
                    "LSMinimumSystemVersion": MINIMUM, "NSHighResolutionCapable": True, "TTTPreviewBuild": tag}
            (contents / "Info.plist").write_bytes(plistlib.dumps(info))
            subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", bundle], check=True)
            bundle.rename(target)
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", target], check=True)
    executable = target / "Contents/MacOS" / APP
    for option in ("--check-settings", "--check-runtime"):
        subprocess.run([executable, option], check=True)
    latest = update_link(target)
    if latest:
        print("Latest Preview", latest)
    print("Playground", home)
    print(target)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dev", action="store_true", help="package the latest make dev executable")
    args = parser.parse_args()
    bundle(ROOT / "blood/out" / ("tiptoptyp-dev" if args.dev else "ttt"))
