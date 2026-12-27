"""Review, apply and undo label plans against open and included source files."""
import argparse
from document import configure, workspace, wait_for

START = r"""\documentclass{article}
\usepackage{amsmath}
\newtheorem{result}{Theorem}
\begin{document}
"""
END = "\\end{document}\n"
BODY = r"""\section{Introduction}
\input{part}
\begin{result}[Continuity]
The result has an optional title.
\end{result}
\begin{align}
x &= 1 \\
y &= 2 \notag \\
z &= 3\label{last}
\end{align}
See \ref{last}.
"""
SOURCE = START + BODY + END
PART = "\\section{Chapter}\\label{heading:1}\n"
ADDED = SOURCE.replace("{Introduction}", r"{Introduction}\label{heading:2}").replace(
    "[Continuity]", r"[Continuity]\label{thm:1}").replace("x &= 1", r"x &= 1\label{eq:1}")
PREFS = {"tex_label_prefixes": {"section": "heading:"}, "tex": {"formatter": "disabled"}}
ADD = "file.add_missing_tex_labels"
COMMENT = "file.comment_unused_tex_labels"
UNNUMBER = "file.unnumber_unused_tex_equations"


def review(s, action):
    s.trigger(action)
    wait_for("review window", lambda: s.focused("Review changes"))
    assert {"Apply", "Cancel", "review.diff", "review.style"} <= s.controls().keys(), s.controls()
    assert len(s.post("windows")["windows"]) == 2


def close(s, action):
    if action == "escape":
        s.key("escape")
    else:
        s.button(action)
    wait_for("editor", lambda: not s.focused("Review changes"))


def adding(opts):
    with workspace("labels.tex", SOURCE, opts, files={"part.tex": PART}, profile=PREFS) as s:
        s.renderer("PDFium")
        s.select(SOURCE.index("Continuity"))
        original = s.selection()
        s.key("cmd+period")
        wait_for("quick label", lambda: s.menu_open("TeX Quick Fix"))
        rows = [c["hint"] for c in s.post("controls")["controls"] if c["name"].startswith("menu.item.")]
        assert "Add label at cursor…" in rows and "Add missing labels in this file…" in rows
        s.key("5")
        wait_for("one theorem", lambda: s.focused("Review changes"))
        close(s, "Apply")
        assert s.source() == SOURCE.replace("[Continuity]", r"[Continuity]\label{thm:1}")
        s.key("cmd+z")
        assert s.source() == SOURCE
        review(s, ADD)
        assert {"review.next", "review.previous"} <= s.controls().keys()
        if opts.capture:
            s.snapshot("unified review")
        s.button("review.next")
        s.button("review.style")
        s.button("review.previous")
        if opts.capture:
            s.snapshot("side by side")
        s.post("resize", 540, 350)
        s.post("wheel", 0, 200)
        s.key("up")
        s.key("right")
        close(s, "escape")
        assert s.source() == SOURCE and s.selection() == original
        review(s, ADD)
        close(s, "Apply")
        assert s.source() == ADDED, s.source()
        assert s.path.read_text() == SOURCE
        assert s.selection()[0] == ADDED.index("Continuity")
        s.renderer("PDFium")
        s.trigger(ADD)
        assert not s.focused("Review changes") and s.source() == ADDED
        s.key("cmd+z")
        assert s.source() == SOURCE and s.selection() == original
        s.key("cmd+shift+z")
        assert s.source() == ADDED
        s.key("cmd+z")
        assert s.source() == SOURCE
    print("PASS 3 added labels, reserved included key, both review layouts, resize, cancellation, undo and redo", flush=True)


def unused(opts):
    source = START + r"""\section{Parent}\label{live}
\input{part}
\begin{align}
a &= b\label{kept}\\
c &= d\label{unused}\\
e &= f\tag{9}\label{tagged}
\end{align}
\begin{equation}x\label{single}\end{equation}
See \eqref{kept}.
""" + END
    with workspace("unused.tex", source, opts, files={"part.tex": PART}, profile=PREFS) as s:
        s.renderer("PDFium")
        s.trigger("tabs.use_for_preview")
        child = s.path.parent / "part.tex"
        s.post("open", str(child))
        s.replace(PART + "See \\ref{live}.\n")
        s.trigger("tabs.previous")
        s.renderer("PDFium")
        for action in (COMMENT, UNNUMBER):
            review(s, action)
            close(s, "Cancel")
            assert s.source() == source
            review(s, action)
            close(s, "Apply")
            expected = source
            if action == COMMENT:
                for name in ("unused", "tagged", "single"):
                    label = f"\\label{{{name}}}"
                    extra = "" if name == "tagged" else "\n"
                    expected = expected.replace(label, f"% ttt:label {label}{extra}")
            else:
                expected = expected.replace("{equation}", "{equation*}").replace(
                    r"\label{unused}", "\\notag% ttt:label \\label{unused}\n").replace(
                    r"\label{single}", "% ttt:label \\label{single}\n")
            assert s.source() == expected, s.source()
            s.renderer("PDFium")
            s.key("cmd+z")
            assert s.source() == source
        s.trigger("tabs.next")
        s.replace(PART)
        assert s.path.read_text() == source and child.read_text() == PART
    print("PASS unsaved cross-file reference, unused labels, tagged rows, starred equation and one-step undo", flush=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser()
    cases = {"add": adding, "unused": unused}
    cli.add_argument("--only", choices=cases)
    args = configure(cli)
    for name in [args.only] if args.only else cases:
        cases[name](args)
