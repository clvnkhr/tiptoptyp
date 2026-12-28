"""Private equation documents, real TeX services, and damaged or late replies."""
import argparse
import tempfile
from pathlib import Path

from document import configure, wait_for, workspace
from mitex import ALL, display, mode, render

SOURCE = ALL + (
    "#let value=  3\n// fmt: off\n#mi(`x +a`)\n// fmt: on\n"
    "😀 #mi( `\\alpha+ x=  y` ) untouched prose.\n#mitex(`x+ y`)\n"
)
PROFILE = {"mitex_auto_enable": True, "ltex": {"enabled": False}}
TOOL = {**PROFILE, "tex": {"formatter": "tex-fmt", "embedded_diagnostics": False}}


def offset(text, needle):
    return len(text[:text.index(needle)].encode("utf-16-le")) // 2


def run(s):
    s.trigger("edit.format")
    return s.post("wait", "format")["format"]


def servers(s):
    return set(s.post("reading")["reading"]["servers"])


def integration(opts):
    with workspace("Equations.typ", SOURCE, opts, profile=PROFILE) as s:
        render(s, opts)
        assert mode(s)["active"] and servers(s) == {"tinymist", "badness", "texlab"}
        before = display(s)
        after = before.replace("x+ y", "x + y").replace("\\alpha+ x=  y", "\\alpha + x = y")
        s.select(offset(before, "untouched"), 9)
        result = run(s)
        assert result["state"] == "done" and result["provider"] == "badness" and result["changed"], result
        assert display(s) == after and s.selection() == [offset(after, "untouched"), 9], (display(s), s.selection())
        assert '#mitex(" x + y ")' in s.source() and "#mi(`x +a`)" in s.source()
        assert s.path.read_text() == SOURCE and not list(s.path.parent.rglob("embedded-*.tex"))
        render(s, opts)
        if opts.capture:
            s.snapshot("formatted math")
        s.key("cmd+z")
        assert display(s) == before and s.source() == SOURCE
        s.select(offset(before, "untouched"))
        s.post("paste", "\n// diag: off\n$\\ref{hidden}$\n// diag: on\n😀 $\\ref{missing}$ here\n")
        s.trigger("view.problems")

        def warnings():
            return [(i, row) for i, row in enumerate(s.post("problems")["issues"]) if row["group"].endswith("badness")]

        wait_for("embedded Badness reference", lambda: bool(warnings()))
        found = warnings()
        assert len(found) == 1 and "missing" in found[0][1]["label"], found
        assert found[0][1]["detail"] == "Equations.typ:10"
        s.button(f"problem.{found[0][0]}")
        assert s.selection() == [offset(display(s), "\\ref{missing}"), len("\\ref{missing}")], s.selection()
        if opts.capture:
            s.snapshot("mapped diagnostic")
        s.key("cmd+z")
        assert s.source() == SOURCE
        wait_for("cleared diagnostic", lambda: not warnings())
        s.key("cmd+alt+m")
        assert not mode(s)["active"]
        wait_for("retired virtual documents", lambda: servers(s) == {"tinymist"})
        s.key("cmd+alt+m")
        wait_for("fresh virtual documents", lambda: servers(s) == {"tinymist", "badness", "texlab"})
        s.key("cmd+s")
        result = s.post("wait", "format")["format"]
        assert result["saved"] and display(s) == after and s.path.read_text() == s.source(), result
    print("PASS private TexLab and Badness, two math styles, guards, selection, undo, save and remapped jumps")


def disabled(opts):
    with workspace("Private.typ", SOURCE, opts, profile=TOOL) as s:
        render(s, opts)
        result = run(s)
        assert result["provider"] == "tex-fmt" and result["state"] == "done" and not result["changed"], result
        assert s.source() == SOURCE and servers(s) == {"tinymist"}
    with workspace("NoMath.typ", "#let x=  1\n#x\n", opts, profile=PROFILE) as s:
        result = run(s)
        assert result["state"] == "done" and not result["changed"] and servers(s) == {"tinymist"}
    print("PASS real tex-fmt with embedded checks off, no TeX processes or edits without equations")


def faults(opts):
    with tempfile.TemporaryDirectory() as folder:
        tool = Path(folder) / "formatter"
        tool.write_text("#!/bin/sh\ntee \"$0.input\" | sed 's/x+ y/x + y/'\n")
        tool.chmod(0o700)
        with workspace("Boundaries.typ", SOURCE, opts, profile=TOOL, env={"TIPTOPTYP_TEX_FMT": str(tool)}) as s:
            original = display(s)
            result = run(s)
            virtual = tool.with_suffix(".input").read_text()
            assert "prose" not in virtual and "#let" not in virtual and virtual.count("-start") == 3
            assert result["changed"] and display(s) == original.replace("x+ y", "x + y"), result
            s.key("cmd+z")
            for bad in ("s/math-1-end/math-0-end/", "s/math-2-start/gone/", "s/x+ y/x$$y/"):
                tool.write_text("#!/bin/sh\nsed -e 's/alpha/changed/' -e '" + bad + "'\n")
                result = run(s)
                assert result["state"] == "failed" and "boundary" in result["error"], result
                assert s.source() == SOURCE
            tool.write_text("#!/bin/sh\nsleep .4\nsed 's/alpha/changed/'\n")
            s.select(0)
            s.trigger("edit.format")
            s.post("text", "later\n")
            assert s.post("wait", "format")["format"]["state"] == "cancelled"
            s.key("cmd+z")
            s.trigger("edit.format")
            s.key("cmd+n")
            assert s.post("wait", "format")["format"]["state"] == "cancelled"
            s.key("cmd+w")
            assert s.source() == s.path.read_text() == SOURCE
    print("PASS no prose on stdin, atomic malformed marker and delimiter rejection, edit and tab departure")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    integration(options)
    disabled(options)
    faults(options)
