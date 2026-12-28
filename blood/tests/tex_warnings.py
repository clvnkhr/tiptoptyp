"""Recoverable TeX notices in Problems with real engines and private input."""
import argparse

from document import configure, workspace, wait_for
from settings_search import prefs, search
from sticky import units

TEX = r"""\documentclass{article}
\begin{document}
\noindent This is the title.\\
Second line.\hbox to 8cm{short}
\par
\noindent Thisdocumentcontainsanextremelylongwordwithnobreaksthatgoeswellpasttherightmarginofourtestdocument.
\par
\noindent Unresolved~\ref{chapter:an-extremely-long-identifier-normally-found-in-a-document-with-lots-of-cross-references}.
\end{document}
"""
ENTRY = TEX.replace(r"Second line.\hbox to 8cm{short}", r"\input{extra file}")
EXTRA = "A line\n" + r"   \hbox to 8cm{short}" + "\n"
CLEAN = "\\documentclass{article}\n\\begin{document}Recovered\\end{document}\n"


def options(engine):
    return {"ltex": {"enabled": False}, "english_grammar": False, "auto_save": False,
            "tex": {"build_engine": engine, "build_driver": "direct", "texlab_enabled": False,
                    "only_cached": True, "lint": False}}


def toggle(s, enabled):
    s.key("cmd+,")
    title = "Show underfull box warnings"
    assert search(s, title)["selected"] == title
    s.key("return")
    assert s.post("settings")["focus"] == "settings.tex.show_underfull_box_warnings"
    s.key("space")
    wait_for("underfull setting saved", lambda: prefs(s)["tex"].get("show_underfull_box_warnings") is enabled)
    s.key("cmd+w")


def rows(s, expected):
    problems = s.post("problems")
    assert not problems["compiler"], problems["compiler"]
    issues = problems["issues"]
    assert len(issues) == expected, issues
    return issues


def jump(s, detail, where, line):
    panel = s.post("panel")
    index = next(i for i, row in enumerate(panel["rows"]) if row["row"]["detail"] == detail)
    s.button(f"problem.{index}")
    assert s.source() == where
    first = where.index(line)
    assert s.selection() == [units(where[:first]), units(line)], s.selection()


def preview(opts, engine):
    with workspace("Warning.draft.tex", TEX, opts, profile=options(engine)) as s:
        s.renderer("PDFium")
        s.trigger("view.problems")
        visible = rows(s, 3)
        assert all(item["group"].startswith("Warning") for item in visible)
        assert visible[0]["detail"] == "Warning.draft.tex:6" and visible[0]["label"].startswith("Overfull ")
        assert visible[1]["detail"] == "Warning.draft.tex:8" and "cross-references" in visible[1]["label"]
        assert visible[2]["detail"] == "Warning.draft.tex" and not visible[2]["value"]
        jump(s, "Warning.draft.tex:6", TEX, TEX.splitlines()[5])
        s.button("build.output")
        assert s.menu_open("Compiler output")
        s.key("cmd+c")
        assert "Underfull" in s.post("clipboard")["clipboard"]
        s.key("escape")
        s.trigger("build.compile")
        assert s.post("wait", "export", 30000)["exported"]
        assert s.post("state")["chrome"]["pdf"]["state"] == "Saved"
        s.trigger("build.toggle_automatic_compilation")
        before = rows(s, 3)
        toggle(s, True)
        full = rows(s, 4)
        assert full[:3] == before and full[3]["detail"] == "Warning.draft.tex:4"
        if opts.capture:
            s.snapshot(engine + " TeX warnings")
        jump(s, "Warning.draft.tex:4", TEX, TEX.splitlines()[3])
        toggle(s, False)
        assert rows(s, 3) == before
        toggle(s, True)
        assert rows(s, 4)[3]["value"] != full[3]["value"]
        assert s.post("state")["chrome"]["pdf"]["state"] == "Saved"
        s.replace(CLEAN)
        assert not rows(s, 0) and not s.post("panel")["rows"]
        s.trigger("build.toggle_automatic_compilation")
        s.renderer("PDFium")
        assert "build.output" not in s.controls()
        s.restore()
        s.renderer("PDFium")
        assert len(rows(s, 4)) == 4 and s.path.read_text() == TEX
    print("PASS", engine, "final pass, filtered warnings, output, selection, export receipt, edit and recovery", flush=True)


def include(opts, engine):
    profile = options(engine)
    profile["tex"]["show_underfull_box_warnings"] = True
    with workspace("Warning.tex", ENTRY, opts, files={"extra file.tex": EXTRA}, profile=profile) as s:
        s.renderer("PDFium")
        s.trigger("view.problems")
        unopened = rows(s, 4)
        assert unopened[0]["detail"] == "extra file.tex:2" and not unopened[0]["value"], unopened[0]
        s.trigger("tabs.use_for_preview")
        part = s.path.with_name("extra file.tex")
        s.post("open", str(part))
        wait_for("included tab", lambda: s.focused("extra file.tex"))
        s.replace(EXTRA + "% overlay\n")
        s.renderer("PDFium")
        assert rows(s, 4)[0]["value"]
        s.post("open", str(s.path))
        wait_for("main tab", lambda: s.focused("Warning.tex"))
        jump(s, "extra file.tex:2", EXTRA + "% overlay\n", EXTRA.splitlines()[1].strip())
        if opts.capture:
            s.snapshot(engine + " open include warning")
        s.replace("Short.\n")
        s.renderer("PDFium")
        assert all(not item["label"].startswith("Underfull ") for item in rows(s, 3))
        s.replace(EXTRA)
        s.renderer("PDFium")
        assert rows(s, 4)[0]["value"] and part.read_text() == EXTRA
        s.key("cmd+w")
        wait_for("main tab", lambda: s.focused("Warning.tex"))
        assert not any(r["value"] for r in s.post("problems")["issues"] if "extra file" in r["detail"])
        assert s.path.read_text() == ENTRY
    print("PASS", engine, "spaced include, unopened row, overlay location, switching tabs, closing and recovery", flush=True)


if __name__ == "__main__":
    args = configure(argparse.ArgumentParser())
    for engine in ("pdf-latex", "tectonic"):
        preview(args, engine)
        include(args, engine)
