"""Use the actual Blood dialogs, project scanner and editor buffers."""
import argparse
from document import workspace, configure, wait_for


MAIN = r"""\documentclass{article}
\usepackage{amsmath}
\begin{document}
\section{Results}\label{thm:a}
\cite[7]{smith, jones}
\input{included}
\bibliographystyle{plain}
\bibliography{references}
\end{document}
"""
SUB = r"""See \eqref{thm:a} and \ref{thm:a}.
\nocite{smith}
% \cite{smith}, \label{thm:a}
\verb|\cite{smith}\ref{thm:a}|
"""
BIB = """@article{smith, author={Smith, T.}, title={First paper}, journal={Journal}, year={2025}}
@article{jones, author={Jones, R.}, title={Second paper, smith}, year={2026}, crossref={smith}}
"""
FILES = {"paper.tex": MAIN, "included.tex": SUB, "references.bib": BIB}
PREFS = {"tex": {"formatter": "disabled"}, "preview_follow_edits": False}


def start(s, at, key="y", replacement="smith2025"):
    s.select(at)
    s.key("cmd+period")
    wait_for("quick actions", lambda: s.menu_open("TeX Quick Fix"))
    rows = [c["hint"] for c in s.post("controls")["controls"] if c["name"].startswith("menu.item.")]
    assert ("Rename citation key…" if key == "y" else "Rename LaTeX label…") in rows, rows
    s.key(key)
    wait_for("key input", lambda: s.menu_open("Rename citation key" if key == "y" else "Rename LaTeX label"))
    s.post("text", replacement)
    s.key("enter")


def review(s):
    def ready():
        if s.focused("Review rename"):
            return True
        if s.focused(s.path.name):
            status = s.post("state")["chrome"]["status"]
            if not status.startswith("Checking project") and "Preview" not in status:
                if "changed" in status or "key" in status or "rename" in status or "declaration" in status:
                    raise AssertionError(status)
        return False
    wait_for("review rename", ready)


def undo_all(s, changed, originals=FILES):
    tabs = s.post("state")["chrome"]["tabs"]
    assert len(tabs) == len(changed) and all(t["dirty"] for t in tabs), tabs
    seen = set()
    for _ in changed:
        chrome = s.post("state")["chrome"]
        name = chrome["tabs"][chrome["active"]]["name"]
        seen.add(name)
        assert s.source() == changed[name], (name, s.source())
        assert (s.path.parent / name).read_text() == FILES[name]
        s.key("cmd+z")
        assert s.source() == originals[name]
        if originals[name] != FILES[name]:
            s.replace(FILES[name])
        s.trigger("tabs.next")
    assert seen == set(changed)


def citation(opts, start_bib=False):
    name = "references.bib" if start_bib else "paper.tex"
    with workspace(name, FILES[name], opts, files=FILES, profile=PREFS) as s:
        if not start_bib:
            s.renderer("PDFium")
        at = FILES[name].index("smith") + 1
        start(s, at)
        review(s)
        s.button("review.next_file")
        review(s)
        s.key("tab")
        review(s)
        s.button("review.style")
        if opts.capture:
            s.snapshot("rename " + name)
        s.key("escape")
        assert s.source() == FILES[name] and len(s.post("state")["chrome"]["tabs"]) == 1
        start(s, at)
        review(s)
        s.button("Apply all")
        report = s.post("wait", "autofix")["autofix"]
        assert report["fixes"] == 4, report
        assert s.selection() == [FILES[name].index("smith"), len("smith2025")]
        if not start_bib:
            s.renderer("PDFium")
        undo_all(s, {
            "paper.tex": MAIN.replace("smith", "smith2025"),
            "included.tex": SUB.replace("smith", "smith2025", 1),
            "references.bib": BIB.replace("{smith", "{smith2025"),
        })
        print("PASS three-file citation from", name, "review, alias-safe edits, crossref, unsaved tabs and undo")


def label(opts):
    with workspace("paper.tex", MAIN, opts, files=FILES, profile=PREFS) as s:
        s.renderer("PDFium")
        s.trigger("tabs.use_for_preview")
        s.post("open", str(s.path.parent / "included.tex"))
        sub = SUB + r"See \ref{thm:a}." + "\n"
        s.replace(sub)
        s.trigger("tabs.previous")
        start(s, MAIN.index("label"), "h", "section:one")
        review(s)
        s.key("enter")
        expected = {"paper.tex": MAIN.replace("thm:a", "section:one"),
                    "included.tex": sub.replace("thm:a", "section:one", 2).replace(r"See \ref{thm:a}", r"See \ref{section:one}")}
        undo_all(s, expected, {**FILES, "included.tex": sub})
        print("PASS rename from a label command, dirty included buffer, comment and verbatim guards")


def cancellation(opts):
    # The large file belongs to the project. No compiler or formatter is
    # needed to trigger the rename while the bibliography is active.
    paper = (r"\ref{not-target} " * 50000) + "\n" + MAIN
    files = {**FILES, "paper.tex": paper, "note.txt": "untouched"}
    with workspace("references.bib", BIB, opts, files=files, profile=PREFS) as s:
        at = BIB.index("smith")
        for action in ("escape", "type", "leave"):
            start(s, at)
            if action == "escape":
                s.key("escape")
            elif action == "type":
                s.post("text", "Z")
            else:
                s.post("open", str(s.path.parent / "note.txt"))
            result = s.post("wait", "autofix")["autofix"]
            assert result["state"] == "cancelled", (action, result)
            if action == "type":
                assert s.source() != BIB
                s.key("cmd+z")
            if action == "leave":
                assert s.source() == "untouched"
                s.trigger("tabs.previous")
            assert s.source() == BIB
        (s.path.parent / "paper.tex").write_text(MAIN)
        start(s, at)
        review(s)
        s.key("escape")
        assert s.source() == BIB
        print("PASS cancel during scan, editing, tab departure, obsolete results and successful retry")


def autosave(opts):
    with workspace("paper.tex", MAIN, opts, files=FILES, profile={**PREFS, "auto_save_delay_ms": 300},
                   extra=("--autosave",)) as s:
        s.renderer("PDFium")
        start(s, MAIN.index("smith"))
        review(s)
        s.key("enter")
        expected = {"paper.tex": MAIN.replace("smith", "smith2025"),
                    "included.tex": SUB.replace("smith", "smith2025", 1),
                    "references.bib": BIB.replace("{smith", "{smith2025")}
        wait_for("three independent autosaves", lambda: all((s.path.parent / name).read_text() == text
                                                            for name, text in expected.items()))
        # The files can be visible before the window consumes the save receipts.
        assert s.post("wait", "save", 10000)["saved"]
        tabs = s.post("state")["chrome"]["tabs"]
        assert {row["name"] for row in tabs} == set(expected) and all(not row["dirty"] for row in tabs)
        print("PASS independent autosaves after rename")


def stale(opts):
    with workspace("paper.tex", MAIN, opts, files=FILES, profile=PREFS) as s:
        s.renderer("PDFium")
        at = MAIN.index("smith")
        start(s, at, replacement="jones")
        result = s.post("wait", "autofix")["autofix"]
        assert result["state"] == "failed" and "already occurs" in result["error"], result
        start(s, at)
        review(s)
        part = s.path.parent / "included.tex"
        part.write_text(SUB + "% External change\n")
        s.key("enter")
        result = s.post("wait", "autofix")["autofix"]
        assert result["state"] == "failed" and "changed" in result["error"], result
        assert s.source() == MAIN and len(s.post("state")["chrome"]["tabs"]) == 1
        assert part.read_text() == SUB + "% External change\n"
        start(s, at)
        review(s)
        s.key("escape")
        assert s.source() == MAIN
        print("PASS collision, stale disk owner rejection, no partial edits and recovery")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    citation(options)
    citation(options, True)
    label(options)
    stale(options)
    cancellation(options)
    autosave(options)
