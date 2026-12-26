"""Check explicit and manual-save formatting, protected source and cancellation."""
import argparse
from pathlib import Path
import tempfile
from document import workspace, configure, wait_for


BODY = "\\begin{itemize}\n\\item   Hello\n\\end{itemize}\n"
SOURCE = "\\documentclass{article}\n\\begin{document}\n" + BODY + "\\end{document}\n"
FORMATTED = SOURCE.replace("\\item", "  \\item")


def tex(opts):
    with workspace("format.tex", SOURCE, opts, profile={"tex": {"formatter": "tex-fmt", "lint": False}}) as s:
        s.renderer("PDFium")
        s.select(SOURCE.index("\\end{document}") + 2)
        s.trigger("edit.format")
        wait_for("actual tex-fmt result", lambda: s.source() == FORMATTED, 4)
        assert s.selection() == [FORMATTED.index("\\end{document}") + 2, 0]
        assert s.path.read_text() == SOURCE
        s.key("cmd+z")
        assert s.source() == SOURCE
        protected = SOURCE.replace(BODY, "% fmt: off\n" + BODY + "% fmt:on\n" + BODY)
        s.replace(protected)
        s.key("cmd+s")
        result = s.post("wait", "format")["format"]
        expected = protected.replace("% fmt:on\n" + BODY, "% fmt:on\n" + BODY.replace("\\item", "  \\item"))
        assert result["saved"] and s.path.read_text() == s.source() == expected, result
        assert s.post("state")["chrome"]["tabs"][0]["dirty"] is False
        s.key("cmd+z")
        assert s.source() == protected and s.path.read_text() == expected
        s.restore()
    print("PASS tex-fmt document, protected regions, exact undo, manual save", flush=True)


def blocks(opts):
    for file, head, tail in (("example.typ", "```TeX", "```"),
                             ("minted.tex", "\\begin{minted}[breaklines]{LaTeX}", "\\end{minted}"),
                             ("listing.tex", "\\begin{lstlisting}[caption={Example, language=Python},language={TeX}]", "\\end{lstlisting}")):
        src = "% before\n" + head + "\n" + "".join("  " + line for line in BODY.splitlines(True)) + tail + "\n% after\n"
        with workspace(file, src, opts) as s:
            s.select(src.index("Hello"))
            s.trigger("edit.format_tex_code_block")
            result = s.post("wait", "format")["format"]
            assert s.source() == src.replace("  \\item", "    \\item"), result
            assert s.path.read_text() == src
            s.key("cmd+z")
            assert s.source() == src
    print("PASS fenced TeX, minted and lstlisting", flush=True)


def failures(opts):
    with tempfile.TemporaryDirectory() as folder:
        tool = Path(folder) / "format"
        tool.write_text("#!/bin/sh\ncat > /dev/null\nsleep 0.40\nprintf 'stale output'\n")
        tool.chmod(0o700)
        with workspace("cancel.tex", SOURCE, opts, profile={"tex": {"formatter": "tex-fmt"}},
                       env={"TIPTOPTYP_TEX_FMT": str(tool)}) as s:
            s.select(0)
            s.trigger("edit.format")
            s.post("text", "% comment\n")
            assert s.post("wait", "format")["format"]["state"] == "cancelled"
            assert s.source() == "% comment\n" + SOURCE
            s.key("cmd+z")
            s.trigger("edit.format")
            s.key("cmd+n")
            s.key("cmd+w")
            assert s.post("wait", "format")["format"]["state"] == "cancelled"
            tool.write_text("#!/bin/sh\ncat > /dev/null\n")
            s.trigger("edit.format")
            assert s.post("wait", "format")["format"]["state"] == "failed"
            assert s.source() == SOURCE == s.path.read_text()
            tool.write_text("#!/bin/sh\ncat > /dev/null\nprintf '\\377\\376'\n")
            s.trigger("edit.format")
            result = s.post("wait", "format")["format"]
            assert result["state"] == "failed" and "UTF-8" in result["error"], result
            assert s.source() == SOURCE == s.path.read_text()
        with workspace("disabled.tex", SOURCE, opts, profile={"tex": {"formatter": "disabled"}}) as s:
            s.trigger("edit.format")
            assert s.post("wait", "format")["format"]["state"] == "disabled"
            s.key("cmd+s")
            assert s.source() == s.path.read_text() == SOURCE
    print("PASS cancellation on edit, owner departure, empty output, invalid UTF-8 and disabled formatter", flush=True)


def language(opts):
    with workspace("badness.tex", SOURCE, opts, profile={"tex": {"formatter": "badness", "lint": False}}) as s:
        s.trigger("edit.format")
        result = s.post("wait", "format")["format"]
        assert result["state"] == "done" and result["provider"] == "badness", result
        assert s.source() != SOURCE and s.path.read_text() == SOURCE
        s.key("cmd+z")
        assert s.source() == SOURCE
    with workspace("format.typ", "#let value=  44\n#value\n", opts) as s:
        s.trigger("edit.format")
        result = s.post("wait", "format")["format"]
        assert result["state"] == "done" and result["provider"] == "tinymist", result
        assert "#let value = 44" in s.source()
        s.key("cmd+z")
        assert s.source() == s.path.read_text()
        s.key("cmd+s")
        result = s.post("wait", "format")["format"]
        assert result["saved"] and s.source() == s.path.read_text() == "#let value = 44\n#value\n", result
    print("PASS Badness and Tinymist formatting from cold start", flush=True)


if __name__ == "__main__":
    tests = dict(tex=tex, blocks=blocks, failures=failures, language=language)
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", action="append", choices=tests)
    args = configure(ap)
    for name in args.only or tests:
        tests[name](args)
