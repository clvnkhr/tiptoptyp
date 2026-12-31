"""Use real macOS TeX tools and page coordinates in docked and detached Blood windows."""
import argparse
from document import configure, workspace, wait_for, EVIDENCE

SOURCE = r"""\documentclass[letterpaper]{article}
\begin{document}
Start of this document.
\newpage
Second page information. Here is the line to synchronise.
\newpage
\input{part}
\end{document}
"""
CHAPTER = "Included chapter on the third page.\n"
SECOND = SOURCE.index("Second page")


def at_page(s, page):
    def painted():
        p = s.post("state")["preview"]
        return p["page"] == page and p["painted"]
    wait_for("SyncTeX page " + str(page), painted)


def click(s, detached=False):
    def run(*args):
        return s.post("preview-window", *args) if detached else s.post(*args)
    box = next(c for c in run("controls")["controls"] if c["name"] == "preview")
    scale = (box["width"] - 4) / 612
    x = box["x"] - box["width"] / 2 + 2 + 163 * scale
    y = box["y"] - box["height"] / 2 + 133 * scale
    run("click", x, y)


def trial(opts, engine, driver):
    prefs = {"tex": {"build_engine": engine, "build_driver": driver}, "preview_follow_edits": False}
    name = f"sync {engine} {driver}.tex"
    with workspace(name, SOURCE, opts, files={"part.tex": CHAPTER}, profile=prefs) as s:
        s.renderer("PDFium")
        owner = s.post("state")["owner"]
        assert s.post("state")["preview"]["count"] == 3
        for detached in [False, True]:
            if detached:
                s.trigger("preview.popout")
                wait_for("popout", lambda: s.post("state")["detached"])
            s.select(SECOND + 8)
            s.key("cmd+shift+j")
            at_page(s, 2)
            wait_for("real SyncTeX forward", lambda: "Revealed source" in s.post("state")["chrome"]["status"])
            if opts.capture and not detached:
                s.snapshot("SyncTeX forward")
            s.select(0)
            click(s, detached)
            wait_for("SyncTeX reverse", lambda: s.selection() == [SECOND, 0])
            assert s.post("state")["pane"] == "source"
            s.trigger("preview.back")
            at_page(s, 1)
        s.trigger("preview.goto")
        s.post("preview-window", "text", "3")
        s.post("preview-window", "key", "enter")
        at_page(s, 3)
        click(s, True)
        wait_for("included source", lambda: s.focused("part.tex"))
        assert s.source() == CHAPTER
        assert s.post("state")["chrome"]["preview_owner"] == owner
        s.post("preview-window", "close")
        at_page(s, 3)
        s.trigger("preview.previous_page")
        at_page(s, 2)
        s.replace("Edited third page, still unsaved.\n")
        s.select(4)
        s.trigger("edit.sync_preview")
        at_page(s, 3)
        assert s.path.read_text() == SOURCE and (s.path.parent / "part.tex").read_text() == CHAPTER
        s.replace(CHAPTER)
        s.renderer("PDFium")
    log = (EVIDENCE / f"journey-{name}.log").read_text()
    assert log.count("ui.synctex.forward") >= 3 and log.count("ui.synctex.reverse") >= 3, log[-500:]
    assert "ui.preview.bounds" in log
    print("PASS", engine, driver if engine != "tectonic" else "built-in", "forward, history, docked and detached reverse, dirty included file", flush=True)


def disabled(opts):
    with workspace("disabled.tex", SOURCE, opts, files={"part.tex": CHAPTER}, profile={"tex": {"synctex": False}}) as s:
        s.renderer("PDFium")
        s.select(SECOND + 4)
        s.trigger("edit.sync_preview")
        wait_for("disabled feedback", lambda: "Enable SyncTeX" in s.post("state")["chrome"]["status"])
        click(s)
        assert s.selection() == [SECOND + 4, 0]
        assert s.post("state")["preview"]["page"] == 1
    print("PASS disabled SyncTeX leaves selection and page unchanged", flush=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser()
    cli.add_argument("--only", choices=("tectonic", "latexmk", "direct"))
    args = configure(cli)
    if not args.only:
        disabled(args)
    for mode in ("tectonic", "latexmk", "direct"):
        if not args.only or args.only == mode:
            trial(args, "tectonic" if mode == "tectonic" else "pdf-latex", "direct" if mode == "direct" else "latexmk")
