"""Accept and dismiss inline language and snippet suggestions through Blood UI."""
import argparse
from document import workspace, configure, wait_for

TEX = "\\documentclass{article}\n\\newcommand{\\journeycommand}{Test}\n\\begin{document}\n\\jour\n\\end{document}"
TYP = "#let journeycommand = 1\n#jour\n"


def active(s):
    return {k: v["hint"] for k, v in s.controls().items() if k.startswith("completion.item.")}


def language(opts):
    for name, text in (("journey.tex", TEX), ("journey.typ", TYP)):
        with workspace(name, text, opts, profile={"tex": {"build_enabled": False}, "auto_save": False}) as s:
            caret = text.rindex("jour") + 4
            completed = text[:caret] + "neycommand" + text[caret:]
            s.select(caret)
            s.key("ctrl+space")
            wait_for("inline completion", lambda: active(s).get("completion.item.0") == "journeycommand")
            assert not s.post("state")["modal"] and s.post("state")["pane"] == "source"
            if opts.capture:
                s.snapshot("completion")
            s.key("tab")
            assert s.source() == completed and not active(s), s.source()
            assert s.post("state")["pane"] == "source"
            s.key("cmd+z")
            assert s.source() == text
            s.key("cmd+shift+z")
            assert s.source() == completed
            s.key("cmd+z")
            s.select(caret)
            s.key("ctrl+space")
            wait_for("second suggestion", lambda: bool(active(s)))
            s.key("escape")
            assert not active(s) and s.source() == text
            s.post("text", "n")
            wait_for("typing auto completion", lambda: bool(active(s)))
            s.button("completion.item.0")
            assert s.source() == completed
            s.key("cmd+z")
            s.restore()
            s.select(caret)
            s.key("ctrl+space")
            s.key("cmd+n")
            assert not active(s) and s.source() == ""
            s.key("cmd+w")
            assert s.source() == text and not active(s)
            s.key("ctrl+space")
            s.select(0)
            assert not active(s)
        print("PASS", name, "cold start, Tab, undo/redo, Escape, typing, pointer, owner departure", flush=True)


def imports(opts):
    body = "\\mathbb{{{1:R}}}{{0}}"
    item = dict(prefix="zzreals", language="tex", description="Real numbers", body=body)
    profile = {"tex": {"completion": False, "build_enabled": False}, "auto_save": False, "snippets": [item]}
    source = "\\documentclass{article}\n% Greek α\n\\begin{document}\n$zzrea$\n\\end{document}\n"
    with workspace("imports.tex", source, opts, profile=profile) as s:
        s.select(source.index("zzrea") + 5)
        s.key("ctrl+space")
        wait_for("local suggestion", lambda: len(active(s)) == 1)
        s.key("enter")
        expected = source.replace("\\begin", "\\usepackage{amssymb}\n\\begin").replace("zzrea", "\\mathbb{R}")
        assert s.source() == expected and s.selection() == [expected.index("R}"), 1], s.source()
        s.post("text", "Z")
        assert s.source() == expected.replace("{R}", "{Z}")
        s.key("cmd+z")
        s.key("cmd+z")
        assert s.source() == source
    print("PASS TeX local snippet, preamble import, rebased fields and atomic undo", flush=True)


if __name__ == "__main__":
    tests = dict(language=language, imports=imports)
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", action="append", choices=tests)
    args = configure(ap)
    for name in args.only or tests:
        tests[name](args)
