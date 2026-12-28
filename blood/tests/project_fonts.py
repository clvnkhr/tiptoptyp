"""Verify local fonts in previews, CLI builds, document and interface selectors."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from document import ROOT, configure, workspace, wait_for
from fonts import open_picker
from menus import closed, menu
from settings_search import prefs
from sticky import strip
from window_alignment import PROFILE, pixels

SOURCE = """#set text(font: "Hack", size: 16pt)
= Project fonts
_Italic_ and *bold*.
iiiiiiii WWWWWWWW 0123456789
#context if measure([iiiiiiii]).width == measure([WWWWWWWW]).width {
  [Using the monospaced project font.]
} else {
  pagebreak()
  [Using a proportional fallback.]
}
"""
FACE = ROOT / "assets/fonts/hack"
REGULAR = FACE / "Hack-Regular.ttf"
BOLD = FACE / "Hack-Bold.ttf"
SUBDIR = "design/type faces"
CONFIG = {**PROFILE, "auto_save": False,
          "typst": {"command": {"argv": "compile --diagnostic-format short --ignore-system-fonts"}},
          "tinymist": {"command": {"argv": "lsp --ignore-system-fonts"}}}


def verify_pdf(path):
    names = subprocess.check_output(["pdffonts", path], text=True, timeout=10)
    assert "Hack-Regular" in names and "Hack-Bold" in names and "Libertinus" not in names, names
    words = subprocess.check_output(["pdftotext", path, "-"], text=True, timeout=10)
    assert "monospaced project font" in " ".join(words.split()), words


def batch(opts):
    with tempfile.TemporaryDirectory(prefix="typst's fonts ") as temp:
        root = Path(temp).resolve()
        project = root / "project"
        fonts = project / SUBDIR
        fonts.mkdir(parents=True)
        (fonts / REGULAR.name).write_bytes(REGULAR.read_bytes())
        (fonts / "HEAVY.TTF").write_bytes(BOLD.read_bytes())
        (fonts / "Broken.otf").write_bytes(b"invalid")
        for ignored in [".git", "target", "node_modules", ".venv", "venv", ".tiptoptyp"]:
            (project / ignored).mkdir()
            (project / ignored / "skip.ttf").write_bytes(REGULAR.read_bytes())
        (project / "other.ttf").symlink_to(REGULAR)
        (project / "loop").symlink_to(project)
        (project / "system").symlink_to(FACE)
        source = project / "main.typ"
        source.write_text(SOURCE)
        raw = subprocess.check_output([opts.binary, "--font-index", project], text=True, timeout=10)
        data = json.loads(raw)
        assert data["directories"] == [str(fonts)], data
        assert len(data["stamps"]) == 2 and all(data["stamps"]), data
        assert sorted(f["weight"] for f in data["faces"]) == [400, 700], data
        assert all(f["family"] == "Hack" for f in data["faces"])
        dest = root / "main.pdf"
        subprocess.run([opts.binary, "compile", source, dest], check=True, capture_output=True, timeout=20)
        verify_pdf(dest)
        assert source.read_text() == SOURCE and not list(project.glob("*.pdf"))
        shared = root / "shared faces"
        shared.mkdir()
        (fonts / "HEAVY.TTF").rename(shared / BOLD.name)
        dest = root / "shared.pdf"
        subprocess.run([opts.binary, "compile", source, dest], check=True, capture_output=True, timeout=20,
                       env={**os.environ, "TYPST_FONT_PATHS": str(shared)})
        verify_pdf(dest)
        print("PASS literal paths, invalid file, excluded caches, symlinks, CLI output, inherited paths and embedded regular and bold faces")


def ui(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    files = {f"{SUBDIR}/{file.name}": file.read_bytes() for file in FACE.glob("*.ttf")}
    with workspace("ProjectFont.typ", SOURCE, opts, files=files, profile=CONFIG) as s:
        def preview(count):
            state = s.post("wait", "preview", 25000)["preview"]
            assert (state["renderer"], state["painted"], state["count"]) == (engine, True, count), state

        # Submit export immediately. It may be requested before discovery returns.
        s.trigger("build.compile")
        assert s.post("wait", "export", 30000)["exported"]
        verify_pdf(s.path.with_suffix(".pdf"))
        preview(1)
        for _ in range(2):
            s.trigger("workspace.refresh")
            preview(1)
            assert s.post("state")["chrome"]["pdf"]["state"] == "Saved"
        s.select(SOURCE.index("font:"))
        s.post("context")
        drop = menu(s, "Document font")
        assert drop["selected"] == "Hack", drop
        assert "menu.item.Hack" in s.controls()
        if opts.capture:
            s.snapshot("Local family and preview")
        s.key("escape")
        closed(s)
        def heading():
            s.select(len(SOURCE))
            img = pixels(opts.binary, s.post("snapshot"))
            h = s.post("editor")["lineHeight"]
            return [strip(img, s.controls()["source"], row*h, h) for row in (1, 2, 3)]

        bundled = heading()
        name = open_picker(s, "code")
        s.post("text", "Hack")
        wait_for("workspace face", lambda: any(key.startswith("menu.item.:project.") for key in s.controls()))
        key = next(k for k in s.controls() if k.startswith("menu.item.:project."))
        if opts.capture:
            s.snapshot("Local editor family")
        s.button(key)
        wait_for("chosen project face", lambda: prefs(s).get("code_font_family") == "Hack")
        chosen = Path(prefs(s)["code_font_path"])
        assert chosen.samefile(s.path.parent / SUBDIR / REGULAR.name), (chosen, s.path, key)
        assert not s.menu_open(name)
        s.key("cmd+w")
        wait_for("main editor", lambda: s.focused(s.path.name))
        assert s.source() == s.path.read_text() == SOURCE
        local = heading()
        assert local == bundled, [a == b for a, b in zip(local, bundled)]
        print("PASS", engine, "project font in preview, immediate export, document menu, persisted editor choice and matching emphasis")
        directory = s.path.parent / SUBDIR
        hidden = s.path.parent / "target"
        hidden.mkdir(exist_ok=True)
        directory.rename(hidden / "moved")
        s.trigger("workspace.refresh")
        preview(2)
        assert s.post("state")["chrome"]["pdf"]["state"] == "Stale"
        s.select(SOURCE.index("font:"))
        s.post("context")
        assert menu(s, "Document font")["selected"] != "Hack"
        s.key("escape")
        (hidden / "moved").rename(directory)
        s.trigger("workspace.refresh")
        preview(1)
        s.select(SOURCE.index("font:"))
        s.key("shift+f10")
        assert menu(s, "Document font")["selected"] == "Hack"
        s.key("escape")
        assert s.source() == s.path.read_text() == SOURCE
        print("PASS", engine, "fresh preview and catalog after removing and restoring faces")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    if not options.interactive:
        batch(options)
    ui(options)
