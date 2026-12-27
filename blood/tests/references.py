"""Convert prose references with real compiler records and private UI input."""
import argparse

from document import workspace, configure, wait_for

MAIN = r"""\documentclass{article}
\newtheorem{theorem}{Theorem}
\newtheorem{lemma}[theorem]{Lemma}
\begin{document}
\section{Work}\label{heading}
\input{body}
See Lemma 1, (1) and Section 1.
% See Lemma 1
\verb|Section 1|
\end{document}
"""
BODY = r"""\begin{lemma}\label{shared}A proof.\end{lemma}
\begin{equation} x = 1 \label{value}\end{equation}
"""
TITLE = "Convert numbered reference…"


def choices(s, at):
    s.select(at)
    s.key("cmd+period")
    wait_for("quick actions", lambda: s.menu_open("TeX Quick Fix"))
    return {c["hint"] for c in s.post("controls")["controls"] if c["name"].startswith("menu.item.")}


def check(s, search, replacement, cancel=False):
    s.renderer("PDFium")
    at = MAIN.index(search, MAIN.index("See Lemma")) + 1
    available = choices(s, at)
    assert TITLE in available, (available, s.post("state")["chrome"].get("status"))
    s.key("6")
    wait_for("review", lambda: s.focused("Review changes"))
    if cancel:
        s.key("escape")
        assert s.source() == MAIN
        return
    s.key("enter")
    expected = MAIN.replace(search, replacement, 1)
    if search == "(1)":
        expected = expected.replace(r"\begin{document}", "\\usepackage{amsmath}\n\\begin{document}")
    assert s.source() == expected, (s.source(), expected)
    assert s.selection() == [expected.index(r"\eqref" if search == "(1)" else r"\ref"), 0]
    assert s.path.read_text() == MAIN
    s.renderer("PDFium")
    s.key("cmd+z")
    assert s.source() == MAIN


def run(opts, engine, driver):
    profile = {"tex": {"formatter": "disabled", "build_engine": engine, "build_driver": driver}}
    with workspace("prose.tex", MAIN, opts, files={"body.tex": BODY}, profile=profile) as s:
        check(s, "Lemma 1", r"Lemma \ref{shared}", True)
        check(s, "Lemma 1", r"Lemma \ref{shared}")
        check(s, "(1)", r"\eqref{value}")
        check(s, "Section 1", r"Section \ref{heading}")
        for token in ["Lemma", "Section"]:
            assert TITLE not in choices(s, MAIN.rindex(token) + 2)
            s.key("escape")
        assert s.source() == MAIN and (s.path.parent / "body.tex").read_text() == BODY
        print("PASS", engine, driver if engine != "tectonic" else "", "nested input, three counters, literal guards, cancel, caret, undo")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--mactex", action="store_true")
    args = configure(parser)
    run(args, "tectonic", "latexmk")
    if args.mactex:
        for mode in ("direct", "latexmk"):
            run(args, "pdf-latex", mode)
