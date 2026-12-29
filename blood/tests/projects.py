"""Compile editable project roots without writing the include or any build litter."""
import argparse
import shutil
import platform
import tempfile
from pathlib import Path
import subprocess

from document import configure, workspace, wait_for, ROOT


def pdf_text(path):
    assert path.read_bytes().startswith(b"%PDF-")
    return subprocess.check_output(["pdftotext", str(path), "-"], text=True)


def pinned(opts, tex):
    entry, includes, main = (
        ("master.tex", "part.tex", "\\documentclass{article}\n\\begin{document}\nMain \\input{part}\n\\end{document}\n") if tex else
        ("master.typ", "part.typ", 'Main #include "part.typ"\n')
    )
    with workspace(entry, main, opts, files={includes: "Saved chapter\n"}) as s:
        renderer = "Tinymist" if opts.interactive and not tex else "PDFium"
        s.renderer(renderer)
        s.trigger("tabs.use_for_preview")
        child = s.path.parent / includes
        s.post("open", str(child))
        wait_for("open included tab", lambda: s.focused(includes))
        s.trigger("build.toggle_automatic_compilation")
        s.trigger("build.refresh_preview")
        first = s.post("wait", "preview", 30000)["preview"]
        assert first["renderer"] == renderer and first["painted"]
        assert s.post("state")["chrome"]["mark"] == "Current"
        s.replace("Intermediate chapter\n")
        chrome = s.post("state")["chrome"]
        assert chrome["paused"] and chrome["mark"] == "Paused", (chrome["caption"], chrome["mark"])
        assert chrome["tabs"][chrome["active"]]["owner"] != chrome["preview_owner"]
        if opts.capture:
            s.snapshot("Changed included chapter")
        try:
            s.post("wait", "preview", 2000)
        except RuntimeError as reason:
            assert "Enable preview first" in str(reason), reason
        else:
            raise AssertionError("A stale pinned preview satisfied wait preview")
        s.trigger("build.refresh_preview")
        next_page = s.post("wait", "preview", 30000)["preview"]
        assert next_page["owner"] == first["owner"] == chrome["preview_owner"]
        assert next_page["revision"] == first["revision"] and next_page["admissions"] > first["admissions"]
        if renderer == "Tinymist":
            assert next_page["generation"] > first["generation"]
        ready = s.post("state")["chrome"]
        assert ready["paused"] and ready["mark"] == "Current"
        s.replace("Revised chapter\n")
        assert s.post("state")["chrome"]["mark"] == "Paused"
        s.trigger("build.toggle_automatic_compilation")
        s.renderer(renderer)
        assert s.post("state")["chrome"]["mark"] == "Current"
        target = s.path.with_suffix(".pdf")
        assert not target.exists()
        s.button("build.options")
        assert s.controls()["menu.item.build.compile"]["hint"] == "Save master.pdf"
        s.button("menu.item.build.compile")
        assert s.post("wait", "export", 30000)["exported"]
        content = pdf_text(target)
        assert "Revised chapter" in content and "Saved chapter" not in content and "Main" in content, content
        assert child.read_text() == "Saved chapter\n" and s.path.read_text() == main
        s.replace(child.read_text())
        s.renderer(renderer)
        s.key("cmd+r")
        assert s.post("wait", "export", 30000)["exported"]
        content = pdf_text(target)
        assert "Saved chapter" in content and "Revised chapter" not in content, content
        assert not [p for p in s.path.parent.iterdir() if p.suffix in (".log", ".aux", ".gz", ".fls")]
    print("PASS pinned", entry, "include, export and restore without disk edits", flush=True)


def magic(opts):
    part = '% !TeX root = "The master.tex"\nFirst chapter\n'
    main = "% !TeX program = pdflatexmk\n\\documentclass{article}\n\\begin{document}\nMain \\input{part}\n\\end{document}\n"
    with workspace("part.tex", part, opts, files={"The master.tex": main}) as s:
        s.renderer("PDFium")
        s.replace(part.replace("First", "Updated"))
        s.renderer("PDFium")
        s.button("build.options")
        assert s.controls()["menu.item.build.compile"]["hint"] == "Save The master.pdf"
        s.key("escape")
        s.button("build.compile")
        assert s.post("wait", "export", 30000)["exported"]
        doc = s.path.parent / "The master.pdf"
        text = pdf_text(doc)
        assert "Main" in text and "Updated chapter" in text and "First" not in text, text
        assert s.path.read_text() == part and not s.path.with_suffix(".pdf").exists()
        s.restore()
    print("PASS TeX magic root with spaces, latexmk, edited child and root-relative publication", flush=True)


def race(opts):
    with tempfile.TemporaryDirectory() as temp:
        bin = Path(temp)
        tool = bin / "blocked-typst"
        marker, release = bin / "reading", bin / "release"
        cpu = "aarch64" if platform.machine() == "arm64" else "x86_64"
        typst = ROOT / "toolchain/bin" / f"typst-{cpu}-apple-darwin"
        tool.write_text('#!/bin/sh\nset -eu\n: > "$READY"\nn=0\nwhile test "$n" -lt 200; do\n    n=$((n+1))\n'
                        '    if test -f "$GO"; then exec "$TYPST_EXE" "$@"; fi\n    sleep .05\ndone\nexit 1\n')
        tool.chmod(0o700)
        env = {"TIPTOPTYP_TYPST": str(tool), "READY": str(marker), "GO": str(release), "TYPST_EXE": str(typst)}
        with workspace("parent.typ", '#include "inc.typ"\n', opts, files={"inc.typ": "Initial\n"}, env=env) as s:
            s.trigger("build.toggle_automatic_compilation")
            s.trigger("tabs.use_for_preview")
            s.post("open", str(s.path.parent / "inc.typ"))
            s.replace("First revision\n")
            s.key("cmd+r")
            wait_for("compiler start", marker.exists)
            s.replace("Second revision\n")
            release.touch()
            try:
                s.post("wait", "export", 10000)
                raise AssertionError("stale chapter was exported")
            except RuntimeError as err:
                assert "No successful export" in str(err), err
            target = s.path.with_suffix(".pdf")
            assert not target.exists()
            s.key("cmd+r")
            assert s.post("wait", "export", 10000)["exported"]
            assert "Second revision" in pdf_text(target)
            release.unlink()
            marker.unlink()
            s.replace("Third revision\n")
            s.key("cmd+r")
            wait_for("cancellable export", marker.exists)
            s.trigger("build.cancel")
            s.trigger("build.cancel")
            release.touch()
            s.replace("Initial\n")
            assert "Second revision" in pdf_text(target)

        marker.unlink(missing_ok=True)
        release.unlink()
        with workspace("external.typ", '#include "outside.typ"\n', opts, files={"outside.typ": "Before.\n"}, env=env) as s:
            s.trigger("build.toggle_automatic_compilation")
            s.key("cmd+r")
            wait_for("blocked export", marker.exists)
            epoch = s.post("watch")["watch"]["epoch"]
            original = s.post("source")["revision"]
            s.path.with_name("outside.typ").write_text("Current chapter.\n")
            wait_for("disk revision", lambda: s.post("watch")["watch"]["epoch"] != epoch)
            release.touch()
            try:
                s.post("wait", "export", 10000)
                raise AssertionError("export admitted after a disk change")
            except RuntimeError as err:
                assert "No successful export" in str(err), err
            target = s.path.with_suffix(".pdf")
            assert not target.exists() and s.post("source")["revision"] == original
            s.key("cmd+r")
            assert s.post("wait", "export", 10000)["exported"] and "Current chapter" in pdf_text(target)
    print("PASS late chapter, recovery, repeated cancellation and retained PDF", flush=True)


if __name__ == "__main__":
    tests = {"typst": lambda a: pinned(a, False), "tex": lambda a: pinned(a, True), "magic": magic, "race": race}
    parser = argparse.ArgumentParser()
    parser.add_argument("--only", choices=tests, action="append")
    args = configure(parser)
    if not shutil.which("pdftotext"):
        raise SystemExit("Install pdftotext for project content checks")
    for key in args.only or tests:
        tests[key](args)
