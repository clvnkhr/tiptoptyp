"""Run the Mathtools and TexLab reference workflow with private pointer input."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import time
from document import configure, workspace, wait_for, EVIDENCE
from window_alignment import pixels
from sticky import strip

SECTION = r"""\numberwithin{equation}{section}
\begin{document}
\section{Numbers}
\label{sec:numbers}
\subsection{Equations}
$\Gamma$.
\eqref{eq:visible}. Compare~\ref{eq:visible}.
\ref{eq:hidden}.
\pageref{sec:numbers}. See~\cite{evans-pde}.
\input{reference-target}"""
SOURCE = r"""% !TEX program = pdflatex
\documentclass{article}
\usepackage{mathtools,hyperref}
\mathtoolsset{showonlyrefs}
""" + SECTION + "\n\\end{document}\n"
VISIBLE = r"""\begin{equation}
  \label{eq:visible}
  a = 42
\end{equation}"""
HIDDEN = r"""\begin{equation}
  \label{eq:hidden}
  b = 20
\end{equation}"""
CHILD = VISIBLE + "\n" + HIDDEN + "\n\\bibliographystyle{plain}\n\\bibliography{reference-hover}\n"
BIB = "@book{evans-pde, author = {Evans, Lawrence C.}, year = {2010}, title = {Partial Differential Equations}, publisher = {AMS}}\n"
FILES = {"reference-target.tex": CHILD, "reference-hover.bib": BIB}
PROFILE = {"tex": {"formatter": "disabled"}, "ltex": {"enabled": False}, "floating_status_history": False,
           "auto_save": False, "hover_delay_ms": 120}
LABEL = r"\label{sec:numbers}"
EQ = r"\eqref{eq:visible}"
REF = r"\ref{eq:visible}"
OTHER = r"\ref{eq:hidden}"


def end(call):
    return SOURCE.index(call) + len(call)


def inline(s, visible=True):
    result = s.post("tex-hints")
    numbers = {v["end"]: v["text"] for v in result["hints"] if v["kind"] == "number"}
    rest = {v["end"]: (v["kind"], v["text"]) for v in result["hints"] if v["kind"] != "number"}
    return numbers == ({end(LABEL): "1", end(EQ): "1.1", end(REF): "1.1"} if visible else {}) and rest == {
        end(LABEL): ("label_refs", "1 ref"), end(r"\cite{evans-pde}"): ("citation", "Evans, 2010"),
        end(r"\input{reference-target}"): ("path", "reference-target.tex")}


def maximize(s, name):
    header = next(row for row in s.post("controls")["controls"] if row["hint"] == name and row["name"].startswith("shelf."))
    pop = next(row for row in s.post("controls")["controls"] if row["name"] == "shelf.pop" and row["y"] == header["y"])
    s.post("click", pop["x"], pop["y"])


def mode(s, name):
    s.key("cmd+,")
    s.post("text", "label numbers")
    s.button(name)
    s.key("cmd+w")
    wait_for(name, lambda: inline(s, name == "Inline"))


def hover(s, call):
    s.select(SOURCE.index(call)+2)
    p = s.post("ime")
    prior = s.selection()
    s.post("hover", p["x"], p["y"] + p["height"]/2)
    wait_for("hover " + call, lambda: s.post("tooltip")["card"], 8)
    assert s.selection() == prior and s.source() == SOURCE
    return s.post("tooltip")


def paths(binary):
    with tempfile.TemporaryDirectory() as name:
        # The app passes Foundation-canonical file names to the worker.
        root = Path(str(Path(name).resolve()).removeprefix("/private"))
        def write(rel, value=""):
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(value)
        def query(active="main.tex"):
            req = {"entry": str(root / "main.tex"), "active": str(root / active), "root": str(root)}
            result = subprocess.run([binary, "--source-index"], input=json.dumps(req), text=True,
                                    check=True, capture_output=True, timeout=12)
            reply = json.loads(result.stdout)
            return [item["text"] for item in reply["details"]], {item["name"] for item in reply["labels"]}
        write("main.tex", r'''α \input "summary" \include{summary.tex} \subfile{chapters/a}
\input{missing} \input{\computed} % \input{summary}
\verb|\input{summary}|
\newcommand{\saved}{\input{summary}}
\includegraphics*[width=.5\textwidth,alt={See \ref{fig:source}}]{figures/plot}
\includegraphics{figures/plot.pdf} \includegraphics{plot}
\includegraphics{missing} \includegraphics{../outside}
\includegraphics{\computed} % \includegraphics{plot}
\input{setup}''')
        for rel in ["summary.tex", "figures/plot.pdf", "plot.png", "plot.pdf", "setup.tex"]:
            write(rel)
        write("chapters/a.tex", r"\input{detail} \input{../summary}")
        write("chapters/detail.tex", r"\label{right}")
        write("detail.tex", r"\label{wrong}")
        names = ["summary.tex", "summary.tex", "chapters/a.tex"]
        files, labels = query()
        assert files == names + ["figures/plot.pdf", "figures/plot.pdf", "setup.tex"], files
        assert labels == {"fig:source", "right"}, labels
        assert query("chapters/a.tex")[0] == ["chapters/detail.tex", "summary.tex"]
        write("setup.tex", r"\graphicspath{{images/}}")
        assert query()[0] == names + ["setup.tex"]
        print("PASS quoted paths, subfiles, unique images, ambiguous names, graphics override")


def typst(opts):
    text = "#let distance = 42pt\n#set text(size: 12pt)\n#distance"
    with workspace("hover.typ", text, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        log = EVIDENCE / "journey-hover.typ.log"
        wait_for("language server", lambda: log.exists() and "language.open tinymist" in log.read_text())
        s.select(text.index("text")+1)
        s.key("cmd+shift+k")
        wait_for("function signature", lambda: s.post("tooltip")["card"])
        assert "let text(" in s.post("tooltip")["card"]["text"]
        s.key("escape")
        s.select(text.rindex("distance")+1)
        p = s.post("ime")
        s.post("hover", p["x"], p["y"]+4)
        wait_for("value", lambda: s.post("tooltip")["card"])
        assert "42pt" in s.post("tooltip")["card"]["text"]
        assert "language.reply tinymist textDocument/hover" in log.read_text()
        if opts.capture:
            s.snapshot("Tinymist sampled value")
        s.post("text", "x")
        assert not s.post("tooltip")["card"]
        s.key("cmd+z")
        assert s.source() == text
        print("PASS Tinymist function signature, sampled value, dismissal on edit")


def run(opts):
    import project_hints
    project_hints.run(opts)
    paths(opts.binary)
    typst(opts)
    theme = "forest-dark" if opts.interactive else "ocean-light"
    with workspace("reference-hover.tex", SOURCE, opts, files=FILES, profile=PROFILE,
                   extra=("--ui-theme", theme)) as s:
        s.key("cmd+alt+p")
        s.renderer("PDFium")
        wait_for("Mathtools compiled label index", lambda: inline(s), 20)
        result = s.post("tex-hints")
        assert {r["name"]: r["number"] for r in result["labels"]} == {
            "sec:numbers": "1", "eq:visible": "1.1", "eq:hidden": ""}
        def sections():
            return [row["hint"] for row in s.post("controls")["controls"]
                    if row["name"].startswith("shelf.") and row["name"] != "shelf.pop"]
        before = sections()
        maximize(s, "Contents")
        assert sections() == ["Contents"]
        headings = s.controls()
        assert headings["tex.heading.0"]["hint"] == "Numbers"
        assert headings["tex.heading.1"]["hint"] == "Equations"
        assert headings["tex.heading.1"]["x"] > headings["tex.heading.0"]["x"]
        if opts.capture:
            s.snapshot("Connected chapter headings")
        s.button("tex.heading.1")
        wait_for("jump to heading", lambda: s.selection() == [SOURCE.index(r"\subsection"), 0])
        count = f"editor.tex_label_refs.{end(LABEL)}"
        s.button(count)
        assert sections() == ["References"]
        s.button(count)
        assert sections() == ["Contents"]
        maximize(s, "Contents")
        assert sections() == before
        maximize(s, "Labels")
        assert sections() == ["Labels"]
        s.button("tex.label.toggle.1")
        disclosure = s.controls()["tex.label.toggle.1"]
        child = s.controls()["tex.reference.1.0"]
        assert child["x"] > disclosure["x"] and child["y"] > disclosure["y"]
        if opts.capture:
            s.snapshot("Included LaTeX labels and separate inline hints")
        s.button("tex.label.toggle.1")
        assert "tex.reference.1.0" not in s.controls()
        maximize(s, "Labels")
        s.key("cmd+2")
        number_rects = {r["end"]: r for r in s.post("tex-hints")["hints"] if r["kind"] == "number"}
        left, right = number_rects[end(EQ)], number_rects[end(REF)]
        assert left["x"] + left["width"] <= right["x"] and abs(left["y"]-right["y"]) < 1
        old = s.path.stat()
        ticket = s.post("tex-hints")["ticket"]
        s.key("cmd+s")
        def refreshed():
            assert inline(s), "Save cleared inlays while the project was refreshing"
            return (s.post("tex-hints")["ticket"] > ticket
                    and (s.path.stat().st_mtime_ns != old.st_mtime_ns or s.path.stat().st_ino != old.st_ino))
        wait_for("unchanged save and reindex", refreshed)
        s.button(count)
        now = s.post("tex-hints")
        assert now["query"] == "=sec:numbers" and now["sections"] == ["References"]
        s.button(count)
        assert s.post("tex-hints")["sections"] == result["sections"] and not s.post("tex-hints")["query"]
        assert s.source() == s.path.read_text() == SOURCE
        s.key("cmd+alt+z")
        card = hover(s, r"\Gamma")
        assert card["card"]["kind"] == "CompactSymbol" and card["card"]["text"] == "Γ", card
        origin, box = card["origin"], card["box"]
        assert 0 < box[3] < 32 and abs(box[1] - origin[1] - origin[3]) <= 4
        assert "ui.language.reply texlab textDocument/hover" in (EVIDENCE/"journey-reference-hover.tex.log").read_text()
        if opts.capture:
            s.snapshot("TexLab compact symbol")
        s.post("click", box[0]+box[2]/2, box[1]+box[3]/2)
        wait_for("expanded symbol", lambda: s.focused("Documentation"))
        s.key("escape")
        mode(s, "Hover")
        for call, title, excerpt, number in [
            (EQ, "reference-target.tex:2", VISIBLE, "1.1"), (REF, "reference-target.tex:2", VISIBLE, "1.1"),
            (OTHER, "reference-target.tex:6", HIDDEN, ""), (LABEL, "reference-hover.tex:8", SECTION.rsplit("\n", 1)[0], "1")
        ]:
            detail = hover(s, call)["card"]
            assert detail["kind"] == "Markdown" and detail["title"] == title and detail["text"] == excerpt and detail["number"] == number, detail
            if call == EQ:
                shot = s.post("snapshot")
                if opts.capture:
                    print("Capture Included equation hover", shot["path"], flush=True)
                x, y, w, h = s.post("tooltip")["box"]
                box = dict(x=x+w/2, y=y+h/2, width=w, height=h)
                content = strip(pixels(opts.binary, shot), box, 32, h-34)
                themes = Path(__file__).resolve().parents[1] / "resources/themes.json"
                colors = next(t["colors"] for t in json.loads(themes.read_text()) if t["id"] == theme)
                for role in ("number", "keyword"):
                    assert content.count(bytes.fromhex(colors[role][1:]) + b"\xff") >= 4, role
        s.key("escape")
        assert not s.post("tooltip")["card"]
        s.key("cmd+shift+k")
        wait_for("keyboard origin", lambda: s.post("tooltip")["card"])
        s.key("cmd+shift+k")
        assert not s.post("tooltip")["card"]
        s.key("cmd+shift+space")
        wait_for("pointer shortcut", lambda: s.post("tooltip")["card"])
        assert s.post("tooltip")["card"]["title"] == "reference-hover.tex:8"
        s.key("cmd+shift+space")
        assert not s.post("tooltip")["card"]
        mode(s, "Inline")
        s.key("cmd+alt+z")
        s.select(SOURCE.index(REF)+2)
        point = s.post("ime")
        s.post("click", point["x"], point["y"]+3)
        assert s.selection() == [SOURCE.index(REF)+2, 0]
        s.post("hover", point["x"], point["y"]+3)
        s.post("hover", 0, 0)
        time.sleep(.25)
        assert not s.post("tooltip")["card"] and not s.post("tooltip")["pending"]
        s.select(SOURCE.index(r"\subsection"))
        s.key("cmd+alt+l")
        assert r"\eqref" not in s.post("display")["display"]
        assert all(r["end"] == end(LABEL) for r in s.post("tex-hints")["hints"])
        s.trigger("editor.expand_all")
        assert inline(s) and s.source() == SOURCE
        s.select(SOURCE.index(EQ))
        s.post("text", "%")
        for _ in range(3):
            assert [item["text"] for item in s.post("tex-hints")["hints"]] == [
                "1", "1 ref", "Evans, 2010", "reference-target.tex"]
            time.sleep(.11)
        assert not s.post("tex-hints")["provisional"]
        s.key("cmd+z")
        wait_for("unchanged definitions recover after undo", lambda: inline(s))
        s.select(SOURCE.index(r"\Gamma"))
        s.post("text", "α")
        def stable():
            hints = s.post("tex-hints")
            assert [h["text"] for h in hints["hints"]] == [
                "1", "1 ref", "1.1", "1.1", "Evans, 2010", "reference-target.tex"]
            assert hints["hints"][2]["end"] == end(EQ) + len("α".encode())
            return not hints["provisional"]
        wait_for("Unicode rebasing", stable)
        s.key("cmd+z")
        wait_for("retired provisional index", lambda: not s.post("tex-hints")["provisional"] and inline(s))
        s.button("editor.tex_number." + str(end(EQ)))
        wait_for("included definition", lambda: s.focused("reference-target.tex"))
        assert s.source() == CHILD and s.selection() == [CHILD.index(r"\label{eq:visible}"), 0]
        assert s.path.read_text() == SOURCE
        for n in range(4):
            s.replace(CHILD.replace("a = 42", f"a = {n}"))
        wait_for("latest child label", lambda: any("a = 3" in t["excerpt"] for t in s.post("tex-hints")["labels"]))
        assert s.path.with_name("reference-target.tex").read_text() == CHILD
        s.replace(CHILD)
        s.key("cmd+w")
        wait_for("owner retired", lambda: s.focused("reference-hover.tex"))
        s.key("cmd+3")
        s.renderer("PDFium")
        wait_for("original numbering", lambda: inline(s), 20)
        assert s.source() == SOURCE
        print("PASS PDFium, Mathtools, TexLab symbol, nested label references, count, citations, paths, Save, adjacent hover and jumps")


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
