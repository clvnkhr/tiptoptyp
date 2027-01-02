"""Hover a real TeX citation and navigate through its PDFium destination."""
import argparse
import sys
import tempfile
import time
from pathlib import Path

from document import ROOT, configure, workspace, wait_for, EVIDENCE
from resize import settled
import preview_pdf_links
import preview_typst_links

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_jump_journeys import prepare_link_preview

PROFILE = {"ltex": {"enabled": False}, "tex": {"build_engine": "pdf-latex", "build_driver": "latexmk"}}


def interaction(s, detached, opts, destination=None):
    def send(*args):
        return s.post("preview-window", *args) if detached else s.post(*args)

    def get(name):
        return next((c for c in send("controls")["controls"] if c["name"] == f"preview.link.{name}"), None)

    def geometry():
        g = send("geometry")
        return [g[k] for k in ("revision", "page", "pages", "zoom", "top", "left")]

    def hover(hit):
        send("hover", hit["x"], hit["y"])

    def hit(name):
        point = get(name)
        send("click", point["x"], point["y"])

    def box():
        assert geometry() == original
        return send("links")["viewport"]

    settled(s, 1, detached)
    wait_for("citation annotation", lambda: get("citation") and get("page"))
    original = geometry()
    cite, section = get("citation"), get("page")
    assert cite["hint"] == "cite.0@Li:Energy" and section["hint"] == "section.4", (cite, section)
    hover(cite)
    hover(section)
    wait_for("section replaces citation", lambda: send("links")["ready"])
    assert send("links")["page"] == 1 and get("bibliography") is None and get("destination")
    if not detached:
        wait_for("unique TeX anchor identifies one label", lambda: (c := get("label")) and
                 "sec:apriori" in c["hint"] and "1 ref" in c["hint"])
        if opts.capture:
            print("Capture TeX label", send("snapshot")["path"], flush=True)
    send("key", "escape")
    assert not send("links")["visible"] and geometry() == original
    hover(cite)
    send("hover", cite["x"]+92, cite["y"]+50)
    time.sleep(.38)
    assert not send("links")["visible"] and not send("links")["busy"]
    hover(cite)
    wait_for("offscreen bibliography", lambda: send("links")["ready"] and get("viewer") and get("bibliography"))
    assert send("links")["page"] == 4
    home = box()
    assert home["left"] == 0 and home["width"] == 1 and 0 < home["height"] < 1, home
    viewer = get("viewer")
    x = viewer["x"] - viewer["width"]*.2
    y = viewer["y"] - viewer["height"]*.28
    send("hover", x, y)
    if opts.capture:
        print("Capture full width", send("snapshot")["path"], flush=True)
    send("wheel", 0, -27, x, y)
    zoom = box()
    assert zoom["width"] < .97 and abs(zoom["left"] - .3*(1-zoom["width"])) < .001
    send("pointer", "down", x, y)
    send("pointer", "move", x+64, y+45)
    send("pointer", "up", x+64, y+45)
    panned = box()
    assert panned["left"] < zoom["left"] - .01 and panned["top"] < zoom["top"] - .01
    if opts.capture:
        print("Capture panned", send("snapshot")["path"], flush=True)
    hit("viewer")
    hit("viewer")
    assert box() == home
    if destination is None:
        hit("close")
        assert not send("links")["visible"] and geometry() == original
    else:
        hit("bibliography")
        wait_for("correct BibTeX source", lambda: s.focused("references.bib"))
        assert s.selection() == [destination, 0] and not send("links")["visible"]
        assert s.post("state")["pane"] == "source"
        assert geometry() == original
    print("PASS", "detached" if detached else "docked", "same number, different anchors, cancel, zoom, drag, reset and exact page stability", flush=True)


def reveal_unlabelled(opts):
    """A target with no directory mapping still has a source location."""
    tex = r"""\documentclass{article}
\usepackage[margin=0.7in]{geometry}
\usepackage[colorlinks]{hyperref}
\begin{document}
A reference with \hyperlink{proof-start}{no label}.
\newpage
\hypertarget{proof-start}{Start of proof.} The energy estimate.
\end{document}
"""
    typ = """#set page(width: 360pt,height: 480pt,margin: 32pt)
A reference with #link((page:2,x:37pt,y:37pt))[no label].
#pagebreak()
Start of proof. The energy estimate.
"""
    name = "SeekTarget.typ" if opts.interactive else "SeekTarget.tex"
    source = typ if opts.interactive else tex
    renderer = "Tinymist" if opts.interactive else "PDFium"
    profile = {**PROFILE, "hover_delay_ms": 110}
    with workspace(name, source, opts, profile=profile, extra=("--ui-theme", "blood-dark")) as s:
        s.post("resize", 1386, 780)
        s.renderer(renderer)
        s.select(0)
        settled(s, 1)
        paper = s.controls()["preview"]
        s.post("hover", paper["x"]+200, paper["y"]+100)
        wait_for("unlabelled annotation", lambda: "preview.link.page" in s.controls())
        hit = s.controls()["preview.link.page"]
        s.post("hover", hit["x"], hit["y"])
        wait_for("source heading", lambda: s.post("links")["ready"] and "preview.link.source" in s.controls())
        assert s.post("links")["page"] == 2 and "preview.link.label" not in s.controls()
        if opts.capture:
            s.snapshot("unlabelled-reference")
        button = s.controls()["preview.link.source"]
        s.post("click", button["x"], button["y"])
        target = source.index("Start of proof")
        low = target if opts.interactive else source.index(r"\hypertarget")
        wait_for("reveal second-page source", lambda: low <= s.selection()[0] <= target+2)
        assert s.post("state")["pane"] == "source" and s.post("geometry")["page"] == 1
        assert not s.post("links")["visible"] and s.path.read_text() == s.source() == source
        print("PASS", renderer, "unlabelled destination maps back to source and keeps the reading position", flush=True)


def check(opts):
    with tempfile.TemporaryDirectory() as path:
        f = prepare_link_preview(Path(path))
        source = f.read_text()
        bib = f.with_name("references.bib").read_text()
    at = bib.index("@article{Li:Energy")
    with workspace("links.tex", source, opts, files={"references.bib": bib}, profile=PROFILE) as s:
        s.renderer("PDFium")
        assert s.post("state")["preview"]["count"] == 4
        interaction(s, False, opts, at)
        assert s.source() == bib and not s.post("state")["chrome"]["tabs"][-1]["dirty"]
        prefix = "% inserted in the unsaved buffer\n"
        s.select(0)
        s.post("text", prefix)
        s.renderer("PDFium")
        s.trigger("preview.popout")
        interaction(s, True, opts, len(prefix)+at)
        assert s.source() == prefix + bib and s.path.with_name("references.bib").read_text() == bib
        s.post("preview-window", "close")
        s.replace(bib)
        s.renderer("PDFium")
        assert s.path.read_text() == source
    trace = (EVIDENCE / "journey-links.tex.log").read_text()
    assert "ui.preview.bounds" in trace and "Li:Energy" not in trace
    print("PASS exact stored and dirty bibliography offsets, pinned owner, unchanged disk and bounded trace", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    preview_pdf_links.exercise(opts, rotated=opts.interactive)
    preview_typst_links.exercise(opts)
    reveal_unlabelled(opts)
    check(opts)
