"""Drive both language indexes in the same directory layout as a preview bundle."""
import argparse
from document import configure, workspace, wait_for
from palette import act

PLAY = ".tiptoptyp/blood/preview-0000/Playground/"
PREFS = {"ltex": {"enabled": False}, "english_grammar": False, "floating_status_history": False,
         "auto_save": False, "hover_delay_ms": 65}
MAIN = '''#set heading(numbering: "1.")
#set math.equation(numbering: "(1)")
= Waves <sec:waves>

Compare @sec:waves with @eq:flux and @eq:flux.

#include "chapters/notes.typ"

#figure(rect(), caption: [Domain]) <fig:domain>
See @fig:domain.

// @ignored <ignored>
#let example = "@string <fake>"
`@verbatim <raw>`
'''
CHILD = '''== Balance <sec:balance>

$ x = 4 $ <eq:flux>

Return to @sec:waves.
'''
TEX = r"""\documentclass{article}
\begin{document}
\section{Waves}\label{sec:waves}
See \ref{sec:waves} twice, \ref{sec:waves}.
\end{document}
"""


def info(s):
    return s.post("inline-hints")


def settled(s, expected):
    state = info(s)
    return (state["ticket"] and not state["provisional"]
            and {l["name"]: (l["number"], len(l["refs"])) for l in state["labels"]} == expected)


def hint(s, kind, end):
    return next((h for h in info(s)["hints"] if h["kind"] == kind and h["end"] == end), None)


def byte_end(text, mark):
    return len(text[:text.index(mark)+len(mark)].encode())


def new_document(s, command, text, marker):
    s.trigger(command)
    wait_for("untitled", lambda: s.focused("Untitled"))
    s.replace(text)
    wait_for("unsaved reference", lambda: settled(s, {"alpha": ("", 1)}))
    h = hint(s, "location", byte_end(text, marker))
    assert h and h["text"] == "L1", info(s)
    s.post("click", h["x"]+2, h["y"]+3)
    wait_for("unsaved declaration", lambda: s.selection() == [text.index("<" if marker[0] == "@" else "\\label"), 0])
    assert s.source() == text
    s.key("cmd+z")
    assert not s.source()
    s.key("cmd+w")


def run(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    style = ("--ui-theme", "ocean-light" if opts.interactive else "forest-dark")
    files = {PLAY+"chapters/notes.typ": CHILD}
    expected = {"sec:waves": ("1.", 2), "sec:balance": ("1.1.", 0), "eq:flux": ("(1)", 2),
                "fig:domain": ("1", 1)}
    with workspace(PLAY+"Waves.typ", MAIN, opts, files, PREFS, extra=style) as s:
        s.renderer(engine)
        s.post("resize", 1480, 944)
        s.button("Labels")
        s.button("References")
        s.trigger("tabs.use_for_preview")
        wait_for("labels and exact Typst formatting", lambda: settled(s, expected), 15)
        assert len([n for n in s.controls() if n.startswith("tex.label.") and "toggle" not in n]) == 4
        assert len([n for n in s.controls() if n.startswith("tex.reference.")]) == 5
        assert hint(s, "label_refs", byte_end(MAIN, "<sec:waves>"))["text"] == "2 refs"
        assert hint(s, "include", byte_end(MAIN, '"chapters/notes.typ"'))["text"] == "2 labels ↗"
        flux = [c["hint"] for n, c in s.controls().items() if n.startswith("tex.reference.") and "eq:flux" in c["hint"]]
        assert len(set(flux)) == 2, flux
        if opts.capture:
            s.snapshot(engine+" project labels")
        s.button("editor.tex_label_refs."+str(byte_end(MAIN, "<sec:waves>")))
        assert info(s)["query"] == "=sec:waves"
        assert len([n for n in s.controls() if n.startswith("tex.reference.") and not n.endswith("clear")]) == 2
        s.button("tex.reference.clear")
        s.select(MAIN.index("@eq:flux")+2)
        act(s, "workspace.toggle_reference_panel")
        assert info(s)["query"] == "=eq:flux"
        s.button("tex.reference.clear")
        h = hint(s, "number", byte_end(MAIN, "@eq:flux"))
        assert h["text"] == "(1)"
        s.post("hover", h["x"]+2, h["y"]+5)
        wait_for("badge hover", lambda: s.post("tooltip")["card"])
        assert s.post("tooltip")["card"]["title"] == "notes.typ:3", s.post("tooltip")
        if opts.capture:
            s.snapshot(engine+" definition hover")
        s.post("hover", 0, 0)
        s.post("click", h["x"]+2, h["y"]+5)
        wait_for("included label", lambda: s.focused("notes.typ"))
        assert s.selection() == [CHILD.index("<eq:flux>"), 0]
        wait_for("child labels", lambda: settled(s, expected) and hint(s, "number", byte_end(CHILD, "<eq:flux>")))
        s.select(0)
        s.post("paste", "$ z = 1 $\n\n")
        expected["eq:flux"] = ("(2)", 2)
        wait_for("unsaved equation number", lambda: settled(s, expected), 15)
        assert (s.path.parent/"chapters/notes.typ").read_text() == CHILD
        s.key("cmd+z")
        expected["eq:flux"] = ("(1)", 2)
        wait_for("restored numbers", lambda: settled(s, expected), 15)
        assert s.source() == CHILD
        s.post("open", str(s.path))
        wait_for("main view", lambda: s.focused("Waves.typ") and settled(s, expected))
        s.select(0)
        before = info(s)["ticket"]
        s.post("paste", "// α🌊\n")
        shifted = byte_end(s.source(), "@eq:flux")
        assert any(h["end"] == shifted and h["text"] == "(1)" for h in info(s)["hints"])
        wait_for("index refreshed before next compilation", lambda: info(s)["ticket"] != before)
        assert hint(s, "number", shifted)["text"] == "(1)"
        s.key("cmd+z")
        wait_for("revision recovery", lambda: settled(s, expected))
        s.button("editor.tex_include."+str(byte_end(MAIN, '"chapters/notes.typ"')))
        wait_for("open include", lambda: s.focused("notes.typ"))
        s.post("open", str(s.path))
        wait_for("main source", lambda: s.focused("Waves.typ"))
        # Leave this edition while another count may still be scheduled.
        s.select(0)
        s.post("paste", "// refresh\n")
        new_document(s, "file.new", "= A <alpha>\n@alpha", "@alpha")
        new_document(s, "file.new_tex", "\\label{alpha}\n\\ref{alpha}", "\\ref{alpha}")
        s.post("open", str(s.path))
        wait_for("return to main", lambda: s.focused("Waves.typ"))
        s.key("cmd+z")
        assert s.source() == s.path.read_text() == MAIN and not s.path.with_suffix(".pdf").exists()
        print("PASS", engine, "project counts, formatted counters, two calls on one line, exact filters, hover, unsaved includes, Unicode, undo, departure and untitled buffers", flush=True)
    with workspace(PLAY+"Example.tex", TEX, opts, profile=PREFS, extra=style) as s:
        s.renderer("PDFium")
        s.post("resize", 1360, 860)
        s.button("Labels")
        s.button("References")
        wait_for("playground TeX reference", lambda: settled(s, {"sec:waves": ("1", 2)}))
        assert hint(s, "label_refs", byte_end(TEX, r"\label{sec:waves}"))["text"] == "2 refs"
        assert len([n for n in s.controls() if n.startswith("tex.reference.")]) == 2
        if opts.capture:
            s.snapshot("TeX playground labels")
        print("PASS TeX labels, refs and compiled numbers in preview app directory", flush=True)


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
