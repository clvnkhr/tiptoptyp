"""Drive the original LaTeXdiff examples through a hidden Blood UI window."""
import argparse
import os
from pathlib import Path
import sys
import tempfile

from document import workspace, configure, wait_for, ROOT

sys.path.insert(0, str(ROOT / "scripts"))
import desktop_ui_latexdiff_journeys as original

OLD = original.LATEXDIFF_OLDER
NEW = original.LATEXDIFF_NEWER
OPTS = original.LATEXDIFF_ARGUMENTS
TEX = {"build_engine": "pdf-latex", "build_driver": "direct", "texlab_enabled": False,
       "lint": False, "formatter": "disabled"}
PREFS = {"tex": TEX, "preview_follow_edits": False}


def start(s, palette=False):
    if palette:
        s.key("cmd+shift+p")
        s.post("text", "Create LaTeX Diff")
        s.key("enter")
    else:
        s.trigger("file.latexdiff")
    wait_for("LaTeXdiff form", lambda: s.focused("Create LaTeX Diff"))
    assert {"latexdiff.generate", "latexdiff.advanced"} <= s.controls().keys()


def form(s):
    return s.post("latexdiff")["latexdiff"]


def write(s, label, val):
    s.post("focus", "latexdiff." + label)
    s.key("cmd+a")
    s.post("text", str(val))


def result(s, output):
    def ready():
        if s.focused("Create LaTeX Diff"):
            raise AssertionError(form(s))
        return s.focused(output.name)

    wait_for("creating LaTeXdiff output", ready, 18)
    assert s.source() == original.latexdiff_artifact(output)
    assert s.post("wait", "export", 30000)["exported"]
    original.latexdiff_pdf_artifact(output.with_suffix(".pdf"))
    s.renderer("PDFium")


def generation(opts):
    files = {"drafts/older draft.tex": OLD, "drafts/newer draft.tex": NEW}
    with workspace("owner.typ", "= Main\n", opts, files, PREFS) as s:
        root = s.path.parent / "drafts"
        older, newer, output = root / "older draft.tex", root / "newer draft.tex", root / "changes.tex"
        inputs = [(older, older.read_bytes()), (newer, newer.read_bytes())]
        owner = s.post("state")["owner"]
        start(s, True)
        original_fields = form(s)
        s.button("latexdiff.markup")
        assert s.menu_open("Markup") and s.focused("Create LaTeX Diff")
        if opts.capture:
            s.snapshot("markup list")
        s.key("down")
        s.key("escape")
        assert form(s) == original_fields and not s.menu_open("Markup")
        s.button("latexdiff.markup")
        s.button("menu.item.Colour")
        assert form(s)["settings"]["markup"] == "color"
        s.key("space")
        assert s.menu_open("Markup")
        s.key("home")
        s.key("enter")
        assert form(s) == original_fields
        s.key("cmd+w")
        assert s.post("state")["owner"] == owner
        start(s)
        write(s, "older", older)
        write(s, "newer", newer)
        assert Path(form(s)["output"]).name == "newer draft-diff.tex"
        write(s, "output", older)
        write(s, "options.arguments", OPTS)
        if opts.capture:
            s.snapshot("LaTeXdiff")
        s.button("latexdiff.generate")
        draft = form(s)
        assert "originals" in draft["error"] and draft["settings"]["command"]["argv"] == OPTS, draft
        assert original.latexdiff_inputs_unchanged(inputs)
        write(s, "output", output)
        assert not form(s)["error"] and not output.exists()
        s.button("latexdiff.generate")
        result(s, output)
        assert original.latexdiff_inputs_unchanged(inputs)
        assert not s.post("state")["chrome"]["tabs"][-1]["dirty"]
        s.key("cmd+w")
        assert s.post("state")["owner"] == owner and s.source() == s.path.read_text()
    print("PASS one-page form, collision, automatic open and pdfLaTeX export, PDFium, originals and owner restored")


def unsaved(opts):
    child = "Included text must survive."
    files = {"older.tex": OLD, "included.tex": child}
    draft = NEW.replace(r"\end{document}", "\\input{included}\n\\end{document}")
    with workspace("main.tex", OLD, opts, files, PREFS) as s:
        root = s.path.parent
        s.replace(draft)
        start(s)
        assert form(s)["include"] and not form(s)["advanced"]
        write(s, "older", root / "older.tex")
        s.button("latexdiff.advanced")
        write(s, "environment", "invalid")
        s.button("latexdiff.generate")
        assert "environment" in form(s)["error"]
        write(s, "environment", '{"TTT_DIFF_MODE":"literal value"}')
        s.button("latexdiff.generate")
        result(s, root / "main-diff.tex")
        assert "Included" in s.source() and "survive" in s.source()
        assert not list(root.glob(".tiptoptyp-latexdiff-*"))
        assert s.path.read_text() == OLD and (root / "included.tex").read_text() == child
        s.key("cmd+w")
        assert s.source() == draft
        s.restore()
    print("PASS unsaved snapshot, environment validation, relative includes, cleanup and unsaved tab preserved")


def collisions(opts):
    with workspace("after.tex", NEW, opts, {"before.tex": OLD, "kept.pdf": b"original PDF"}, PREFS) as s:
        root = s.path.parent
        earlier = root / "before.tex"
        (root / "alias.tex").symlink_to(earlier)
        os.link(earlier, root / "hardlink.tex")
        start(s)
        write(s, "older", earlier)
        for name in ("alias.tex", "hardlink.tex"):
            write(s, "output", root / name)
            s.key("enter")
            assert "new output" in form(s)["error"]
        write(s, "output", root / "kept.tex")
        s.key("enter")
        wait_for("safe new tab", lambda: s.focused("kept.tex"))
        s.renderer("PDFium")
        assert (root / "kept.pdf").read_bytes() == b"original PDF"
        assert earlier.read_text() == OLD and s.path.read_text() == NEW
    print("PASS symbolic link, hard link and existing PDF preserved")


def ended(pid):
    try:
        os.kill(pid, 0)
        return False
    except ProcessLookupError:
        return True


def cancel(opts):
    with tempfile.TemporaryDirectory(prefix="ttt tool ") as temp:
        helper = Path(temp) / "controlled latexdiff"
        helper.write_text('#!/bin/sh\nprintf "%s" "$$" > worker.pid\nexec /bin/sleep 30\n')
        helper.chmod(0o700)
        profile = {**PREFS, "latexdiff": {"executable": str(helper)}}
        with workspace("newer.tex", OLD, opts, {"older.tex": OLD}, profile) as s:
            root = s.path.parent
            receipt = root / "worker.pid"
            s.replace(NEW)
            start(s)
            write(s, "older", root / "older.tex")
            s.button("latexdiff.generate")
            wait_for("controlled process start", lambda: receipt.exists() and receipt.read_text().isdigit())
            pid = int(receipt.read_text())
            assert s.focused("Creating LaTeX Diff") and not ended(pid)
            assert len(list(root.glob(".tiptoptyp-latexdiff-*"))) == 1
            s.button("Cancel")
            wait_for("process stopped", lambda: ended(pid) and not list(root.glob(".tiptoptyp-latexdiff-*")))
            assert "cancelled" in form(s)["error"]
            assert not (root / "newer-diff.tex").exists()
            s.button("latexdiff.advanced")
            write(s, "executable", "/usr/bin/false")
            s.button("latexdiff.generate")
            wait_for("failed generation", lambda: s.focused("Create LaTeX Diff"))
            assert "failed" in form(s)["error"]
            assert not list(root.glob(".tiptoptyp-latexdiff-*"))
            s.key("escape")
            assert s.source() == NEW and s.path.read_text() == OLD
            s.restore()
    print("PASS cancel stops the actual process, failure cleanup, no generated files, unsaved source retained")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    generation(options)
    unsaved(options)
    collisions(options)
    cancel(options)
