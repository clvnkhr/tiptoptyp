"""Drive the nonmodal Typst browser with real manifests in disposable roots."""
import argparse
import json
from document import configure, workspace, wait_for
from menus import point
from scenes import standalone
from window_alignment import frame_check, pixels
from window_input import click, control

SOURCE = "= Package browser\n\nA clean source file.\n"
DATA = "prefs/typst/packages"
CACHE = "prefs/cache/typst/packages"
INDEX = "prefs/packages-index.json"
PUBLIC = [
    ("cetz", "0.3.4", "Draw illustrations, plots and diagrams directly in Typst."),
    ("fletcher", "0.5.7", "Node and edge diagrams with flexible layouts."),
    ("mitex", "0.2.4", "Render familiar LaTeX math commands in a Typst document."),
]
LOCAL = "Shared theorem environments and notation for a research project."
CETZ = "@preview/cetz"
COPY = '#import "@preview/cetz:0.3.4": *'


def manifest(name, version, description=""):
    return (f"[package]\nname = '{name}'\nversion = '{version}'\nentrypoint = 'lib.typ'\n"
            f"description = '{description}'\nauthors = ['Ada Lovelace']\n")


def sample():
    return {
        INDEX: json.dumps([dict(name=name, version=version, description=text,
                                homepage=f"https://typst.app/universe/package/{name}")
                           for name, version, text in PUBLIC]),
        f"{DATA}/preview/cetz/0.3.3/typst.toml": manifest("cetz", "0.3.3"),
        f"{DATA}/preview/fletcher/0.5.7/typst.toml": manifest("fletcher", "0.5.7"),
        f"{DATA}/local/research-notes/0.1.0/typst.toml": manifest("research-notes", "0.1.0", LOCAL),
    }


def ready(s, previous=None):
    def finished():
        state = s.post("packages")
        return state["epoch"] != previous and not state["loading"]
    wait_for("package catalogs", finished)
    return s.post("packages")


def refresh(s):
    before = s.post("packages")["epoch"]
    point(s, "packages.refresh")
    return ready(s, before)


def shot(s, frames, name):
    event = s.post("snapshot")
    frames.append((dict(event, label=name), s.post("controls")["controls"], "packages"))
    return event


def open_browser(s):
    s.key("cmd+alt+shift+p")
    wait_for("Typst package browser", lambda: s.focused("Settings"))
    assert not s.post("state")["modal"]
    return ready(s)


def browse(opts, frames):
    theme = "ocean-light" if opts.interactive else "forest-dark"
    with workspace("Packages.typ", SOURCE, opts, sample(), extra=("--ui-theme", theme)) as s:
        s.renderer(opts.renderer)
        editor = s.controls()["source"]
        owner = s.post("state")["owner"]
        state = open_browser(s)
        assert state["packages"] == ["@local/research-notes", CETZ, "@preview/fletcher", "@preview/mitex"], state
        assert state["status"] == "3 installed  ·  1 update"
        shot1 = shot(s, frames, "browser")
        named = dict(shot1, path=standalone(opts, theme, "packages"))
        assert pixels(opts.binary, shot1) == pixels(opts.binary, named), (shot1["path"], named["path"])
        print("PASS package shortcut and CLI scene render identical pixels", flush=True)
        for name, count in (("Installed", 3), ("Available", 3), ("Updates", 1), ("All", 4)):
            click(s, "settings", s.controls()[f"packages.filter.{name}"])
            state = s.post("packages")
            assert state["filter"] == name and len(state["packages"]) == count, state
        s.post("text", "ADA diagrams")
        assert s.post("packages")["packages"] == [CETZ, "@preview/fletcher"]
        s.key("down")
        s.key("down")
        s.key("enter")
        assert s.post("clipboard")["clipboard"] == '#import "@preview/fletcher:0.5.7": *'
        s.key("cmd+f")
        s.post("type", "cetz")
        s.key("enter")
        assert s.post("clipboard")["clipboard"] == COPY
        point(s, "packages.versions")
        shot(s, frames, "installed-release")
        s.post("resize", 360, 280)
        shot(s, frames, "compact")
        s.post("wheel", 0, 120, 80, 180)
        point(s, "packages.remove")
        assert s.post("packages")["confirm"] == "@preview/cetz:0.3.3"
        shot(s, frames, "compact-confirmation")
        s.key("enter")
        assert s.post("packages")["confirm"]
        s.key("escape")
        s.post("resize", 730, 560)
        click(s, "editor", editor, "right")
        assert any(w.get("menu") == "Editor actions" for w in s.post("windows")["windows"])
        s.post("window", "key", "editor", "escape")
        s.post("window", "key", "editor", "cmd+n")
        assert s.post("state")["owner"] != owner
        assert s.post("packages")["query"] == "cetz"
        s.key("escape")
        assert s.post("packages")["packages"] is None
        s.button("Manage Typst packages")
        assert ready(s)["query"] == ""
        click(s, "settings", control(s, "Copy import @local/research-notes:0.1.0"))
        assert s.post("clipboard")["clipboard"] == '#import "@local/research-notes:0.1.0": *'
        s.key("cmd+w")
        assert len(s.post("state")["chrome"]["tabs"]) == 2
        s.key("cmd+w")
        assert s.post("state")["owner"] == owner and s.source() == SOURCE
        print("PASS filters, metadata search, keyboard, copy, independent editor input and return to Resources", flush=True)


def installations(opts, frames):
    files = sample()
    folder = f"{CACHE}/preview/cetz/0.3.3"
    files[f"{folder}/typst.toml"] = manifest("cetz", "0.3.3")
    files[f"{folder}/lib.typ"] = "Cache release\n"
    files[f"{CACHE}/preview/cetz/0.2.0/typst.toml"] = manifest("cetz", "0.2.0")
    files[f"{DATA}/preview/broken/0.1.0/typst.toml"] = manifest("mismatch", "0.1.0")
    files[f"{CACHE}/preview/unparseable/0.1.0/typst.toml"] = "invalid = \n"
    with workspace("PackageCopies.typ", SOURCE, opts, files) as s:
        s.renderer(opts.renderer)
        root = s.path.parent
        copy = root / folder
        kept = root / DATA / "preview/cetz/0.3.3"
        (copy.parent / "0.3.1").symlink_to(kept, target_is_directory=True)
        linked = copy.parent / "0.3.2"
        linked.mkdir()
        (linked / "typst.toml").symlink_to(kept / "typst.toml")
        state = open_browser(s)
        assert len(state["packages"]) == 4 and state["skipped"] == 3, state
        point(s, "packages.filter.Updates")
        point(s, "packages.versions")
        controls = [c["hint"] for c in s.post("controls")["controls"] if c["name"] == "packages.remove"]
        assert controls == ["Uninstall @preview/cetz:0.3.3 data", "Uninstall @preview/cetz:0.3.3 cache",
                            "Uninstall @preview/cetz:0.2.0 cache"], controls
        shot(s, frames, "duplicate-roots")
        remove = controls[1]
        click(s, "settings", control(s, remove))
        shot(s, frames, "confirm-removal")
        point(s, "packages.cancel")
        assert copy.is_dir() and not s.post("packages")["confirm"]
        s.button(remove)
        previous = s.post("packages")["epoch"]
        (copy / "typst.toml").write_text(manifest("cetz", "0.3.3", "replaced"))
        point(s, "packages.confirm")
        assert "changed" in ready(s, previous)["status"] and copy.is_dir()
        s.button(remove)
        original = copy.with_name("parked")
        copy.rename(original)
        copy.symlink_to(kept, target_is_directory=True)
        previous = s.post("packages")["epoch"]
        point(s, "packages.confirm")
        assert "changed" in ready(s, previous)["status"] and copy.is_symlink() and kept.is_dir()
        copy.unlink()
        original.rename(copy)
        refresh(s)
        s.button(remove)
        previous = s.post("packages")["epoch"]
        point(s, "packages.confirm")
        assert "Trash" in ready(s, previous)["status"]
        saved = list((root / "prefs").glob("Removed-*/lib.typ"))
        assert len(saved) == 1 and saved[0].read_text() == "Cache release\n"
        assert not copy.exists() and kept.is_dir() and (copy.parent / "0.2.0").is_dir()
        assert (copy.parent / "0.3.1").is_symlink() and (linked / "typst.toml").is_symlink()
        assert remove not in [c["hint"] for c in s.post("controls")["controls"]]
        s.key("cmd+w")
        assert s.source() == SOURCE
        print("PASS cancel, replaced manifest, linked folder, move only the confirmed copy within a disposable profile", flush=True)

def recovery(opts, frames):
    files = sample()
    files[INDEX] = "not a registry"
    with workspace("PackageRefresh.typ", SOURCE, opts, files) as s:
        s.renderer(opts.renderer)
        state = open_browser(s)
        assert len(state["packages"]) == 3 and "Offline" in state["status"]
        s.post("type", "cetz")
        point(s, "packages.copy")
        assert s.post("clipboard")["clipboard"] == '#import "@preview/cetz:0.3.3": *'
        registry = s.path.parent / INDEX
        public = json.loads(sample()[INDEX])
        public.extend({"name": f"atlas-{i:03}", "version": "1.0.0", "description": "Uses CeTZ."} for i in range(200))
        registry.write_text(json.dumps(public))
        state = refresh(s)
        assert state["query"] == "cetz" and len(state["packages"]) == 201 and state["selected"] == CETZ
        shot(s, frames, "exact-search")
        s.key("enter")
        assert s.post("clipboard")["clipboard"] == COPY
        at = control(s, "Copy import @preview/cetz:0.3.4")
        s.post("pointer", "down", at["x"], at["y"])
        s.post("wheel", 0, 9000, 300, 148)
        s.post("pointer", "up", at["x"], at["y"])
        assert s.post("clipboard")["clipboard"] == COPY
        assert len(s.post("controls")["controls"]) < 35
        registry.write_text("[{}]")
        state = refresh(s)
        assert "previous" in state["status"] and len(state["packages"]) == 201
        registry.write_text(sample()[INDEX])
        assert refresh(s)["packages"] == [CETZ]
        s.key("cmd+w")
        print("PASS offline fallback, refresh, exact name first, bounded controls, stale press and registry recovery", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    opts.renderer = "Tinymist" if opts.interactive else "PDFium"
    frames = []
    browse(opts, frames)
    installations(opts, frames)
    recovery(opts, frames)
    frame_check(opts, frames, "packages")
