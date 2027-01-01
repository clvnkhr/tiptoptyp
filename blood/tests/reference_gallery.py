"""Pair retained Rust viewport PNGs with isolated Blood renders of the same scenes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
from typing import NamedTuple

from document import ROOT, configure, opened, wait_for
from explorer import menu as file_actions
from menus import menu, point
from parity import SCENE_REPLACEMENTS
from scenes import control_bounds, region, scene_profile
from window_alignment import SOURCE, pixels

REFERENCES = ROOT / "docs/ui-snapshots"
CAPTURES = ROOT / ".tiptoptyp/screenshots/blood"


class Pair(NamedTuple):
    rust_image: str
    rust_scene: str
    blood_image: str
    blood_scene: str
    theme: str


def manifest():
    # Take the job selection from the maintained gallery, including its dark variants.
    fields = [line.split("\t") for line in (REFERENCES / "gallery-manifest.tsv").read_text().splitlines()]
    themes = {row[2]: row[1] for row in fields if row[0] == "theme"}
    scenes = {row[3]: row[1] for row in fields if row[0] == "scene"}
    requested = subprocess.check_output(
        ["bash", ROOT / "scripts/capture-theme-gallery.sh", "--print-manifest"], text=True,
        env={k: v for k, v in os.environ.items() if not k.startswith("TIPTOPTYP_UI_")}).splitlines()
    assert requested and len(set(requested)) == len(requested)
    for name in requested:
        stem, slug = Path(name).stem.split("--")
        assert Path(name).name == name and name.endswith(".png")
        reference = scenes[stem]
        scene = SCENE_REPLACEMENTS.get(reference, reference)
        blood_name = name.replace(reference + "--", scene + "--")
        assert reference == scene or blood_name != name, name
        yield Pair(name, reference, blood_name, scene, themes[slug])


def selection(s, scene, text):
    """Measure the actual control reached through input, in logical points."""
    if scene == "diagnostic-tooltip":
        wait_for("located error", lambda: s.post("problems")["issues"])
        s.trigger("view.code")
        s.trigger("view.problems")
        s.post("focus", "source")
        s.select(text.index("#rgb"))
        s.trigger("editor.caret_tooltip")
        wait_for(scene, lambda: s.post("tooltip")["card"])
        tip = s.post("tooltip")
        assert tip["card"]["kind"] == "Diagnostic" and tip["card"]["severity"] == 1
        return tip["box"]
    if scene == "find-replace":
        s.key("cmd+alt+f")
        s.post("text", "the")
        s.key("tab")
        s.post("text", "estimate")
        wait_for("populated Find", lambda: "/" in s.post("find")["find"]["summary"])
        return control_bounds(s, "find.toggle", "find.query", "find.replacement", "find.close", "edit.replace_all")
    if scene == "preview-controls":
        s.button("preview.restore")
        s.button("preview.outline")
        wait_for("loaded outline", lambda: s.post("state")["preview"]["search"]["outline"] > 0)
        return control_bounds(s, "preview.bar")
    if scene in ("file-menu", "edit-menu"):
        name = scene.split("-")[0]
        point(s, "menu." + name)
        return menu(s, name.title())["bounds"]
    if scene == "editor-context-menu":
        s.select(0)
        s.key("shift+f10")
        return menu(s, "Editor actions")["bounds"]
    if scene == "explorer-context-menu":
        file_actions(s, s.path.name)
        return menu(s, "File actions")["bounds"]
    if scene == "rename-inline":
        file_actions(s, s.path.name, "rename")
        wait_for("Editable file name", lambda: s.menu_open("Rename"))
        return menu(s, "Rename")["bounds"]
    assert scene == "workspace-chooser"
    s.trigger("file.recent")
    bounds = menu(s, "Local workspaces")["bounds"]
    rows = [h for h in s.post("controls")["controls"] if h["name"].startswith("menu.item.")]
    assert len(rows) == 5 and [h["hint"] for h in rows[3:]] == ["Annual report", "Research notes"], rows
    return bounds


def focus(opts, scene, theme, work, source, text, path):
    """Center inline Blood views whose Rust equivalents are separate surfaces."""
    if scene not in ("file-menu", "edit-menu", "editor-context-menu", "explorer-context-menu",
                     "workspace-chooser", "find-replace", "preview-controls", "diagnostic-tooltip", "rename-inline"):
        return None
    settings = scene_profile()
    if scene == "workspace-chooser":
        # Opening the current project supplies the first row. Seeding it a
        # second time can add both /tmp and /private/tmp versions on macOS.
        notes = work / "Recent/Research notes"
        notes.mkdir()
        settings["recent_workspaces"] = [str(notes)]
    prefs = work / "prefs"
    prefs.mkdir(exist_ok=True)
    (prefs / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(settings)}))
    forced = scene == "preview-controls"
    extra = ("--ui-theme", theme) + (("--pdfium",) if forced else ())
    with opened(source, opts, work, extra=extra, env={"GIT_CEILING_DIRECTORIES": str(work.resolve())}) as s:
        if scene != "diagnostic-tooltip":
            s.renderer("Tinymist" if opts.interactive and not forced else "PDFium")
        bounds = selection(s, scene, text)
        shot = s.post("snapshot")
        measured = pixels(opts.binary, shot)
        named = pixels(opts.binary, dict(shot, path=path))
        assert s.source() == text == source.read_text()
        # The command rows above the two recent folders are identical. Their
        # hints below use absolute paths in drive and relative sample paths in
        # the named scene. Leave those two rows visible but out of the assertion.
        check = bounds
        if scene == "workspace-chooser":
            x, y, width, height = bounds
            action = s.controls()["menu.item.overleaf"]
            check = (x, y, width, action["y"]+action["height"]/2-y)
        assert region(measured, check) == region(named, check), (scene, theme, check)
        scale = measured[3]
        x, y, width, height = bounds
        left, top = round(x*scale), round(y*scale)
        return [left, top, round((x+width)*scale)-left, round((y+height)*scale)-top]


def capture(opts, folder, name, scene, theme):
    with tempfile.TemporaryDirectory(dir=folder) as stage:
        work = Path(stage)
        project = "Recent/Annual report" if scene == "workspace-chooser" else "Theme gallery workspace"
        source = work / project / "theme-fixture.typ"
        source.parent.mkdir(parents=True)
        # The checked-in gallery file compiles. Create the extra '#' error only in
        # the disposable diagnostic example so the real diagnostic card can open.
        text = SOURCE
        if scene == "diagnostic-tooltip":
            text = text.replace("#let accent = rgb", "#let accent = #rgb")
            assert text != SOURCE
        source.write_text(text)
        args = [opts.binary, "--partial" if opts.interactive else "--pdfium", "--ui-theme", theme,
                "--ui-snapshot-scene", scene, "--ui-screenshot-latest", "--ui-screenshot-settle", "3",
                "--ui-screenshot-exit", source]
        # The two windows share a disposable project below the checkout.
        # Its parent repository can change the sidebar behind a rounded menu.
        env = {k: v for k, v in os.environ.items() if not k.startswith(("TIPTOPTYP_UI_", "GIT_"))}
        env.update(GIT_CEILING_DIRECTORIES=str(work.resolve()), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
        run = subprocess.run(args, cwd=work, env={**env, "TIPTOPTYP_UI_TRACE": "1"},
                             capture_output=True, text=True, timeout=45)
        assert not run.returncode, (name, run.returncode, run.stderr[-500:])
        path = work / ".tiptoptyp/screenshots/blood/latest" / name
        assert run.stdout.splitlines() == [str(path)] and path.is_file() and not path.is_symlink(), run.stdout
        assert source.read_text() == text and "ui.window.headless backend=BloodUI" in run.stderr
        reports = [json.loads(line) for line in run.stderr.splitlines() if line.startswith('{"page"')]
        page = reports[-1] if reports else {}
        if scene in ("main", "pdfium-preview", "preview-controls"):
            expected = "Tinymist" if scene == "main" and opts.interactive else "PDFium"
            assert page.get("painted") and page["renderer"] == expected, (scene, page)
        box = focus(opts, scene, theme, work, source, text, path)
        shutil.move(path, folder / name)
        return {"focus": box, "bounds": [s for s in run.stderr.splitlines() if s.startswith("ui.preview.bounds")],
                "renderer": page.get("renderer", ""), "painted": page.get("painted", False)}


def describe(binary, path, folder):
    data = path.read_bytes()
    assert data.startswith(b"\x89PNG\r\n\x1a\n") and len(data) > 1024, path
    w, h = struct.unpack(">II", data[16:24])
    assert 0 < w <= 8192 and 0 < h <= 8192
    rgba, *_ = pixels(binary, {"path": path, "frame": {"size": [w, h], "scale": 1}})
    alpha = rgba[3::4]
    assert max(alpha) > 0 and len(set(rgba[::4])) >= 8, path
    # Keep the unmodified image. Only the review page may fit to the visible area.
    top = (len(alpha) - len(alpha.lstrip(b"\0"))) // w
    bottom = (len(alpha.rstrip(b"\0")) + w - 1) // w
    left, right = w, 0
    for y in range(top, bottom):
        row = alpha[y*w:(y+1)*w]
        left = min(left, w - len(row.lstrip(b"\0")))
        right = max(right, len(row.rstrip(b"\0")))
        if left == 0 and right == w:
            break
    return {"file": os.path.relpath(path, folder), "width": w, "height": h,
            "visible": [left, top, right-left, bottom-top], "alpha": [min(alpha), max(alpha)],
            "sha256": hashlib.sha256(data).hexdigest()}


def compare(opts):
    binary = hashlib.sha256(opts.binary.read_bytes()).hexdigest()
    CAPTURES.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix=f"compare-{binary[:12]}-", dir=CAPTURES))
    references = folder / "rust"
    references.mkdir()
    rows = []
    jobs = list(manifest())
    available = set(json.loads(subprocess.check_output([opts.binary, "scenes"], timeout=5)))
    missing = {job.blood_scene for job in jobs} - available
    assert not missing, missing
    assert len({job.blood_image for job in jobs}) == len(jobs), "Duplicate capture name"
    for original, reference, name, scene, theme in jobs:
        report = capture(opts, folder, name, scene, theme)
        shutil.copyfile(REFERENCES / "latest" / original, references / original)
        row = {"scene": scene, "reference": reference, "theme": theme, **report,
               "rust": describe(opts.binary, references / original, folder),
               "blood": describe(opts.binary, folder / name, folder)}
        rows.append(row)
        print("Matched", name, report["renderer"] or "UI", flush=True)
    assert hashlib.sha256(opts.binary.read_bytes()).hexdigest() == binary, "Build changed during capture"
    result = {"binary": binary, "pairs": rows}
    (folder / "frames.json").write_text(json.dumps(result, indent=2) + "\n")
    template = Path(__file__).with_name("reference_gallery.html").read_text()
    viewer = folder / "index.html"
    viewer.write_text(template.replace("__FRAMES__", json.dumps(result).replace("<", r"\u003c")))
    print("PASS", len(rows), "matched gallery views", viewer, flush=True)


if __name__ == "__main__":
    compare(configure(argparse.ArgumentParser()))
