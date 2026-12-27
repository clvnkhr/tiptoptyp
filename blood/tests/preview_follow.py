"""Automatic edit navigation, independent settings and user overrides."""
import argparse
import json
import time

from document import configure, workspace, wait_for, EVIDENCE
from resize import settled, TALL, PROFILE


def toggle(s, key, expected):
    s.key("cmd+,")
    s.post("text", key)
    s.key("enter")
    profile = s.path.parent / "prefs/app.ron"

    def check():
        saved = json.loads(json.loads(profile.read_text())["tiptoptyp.settings.v1"])
        return saved.get(key) is expected
    wait_for(f"{key} saved as {expected}", check)
    s.key("cmd+w")


def turn(s, page, renderer, follow, override=False):
    place = settled(s)
    old = s.source()
    target = "PDFium resident row 7" if renderer == "PDFium" else "Target paragraph"
    offset = old.index(target, old.index(f"page {page}")) + len(target)
    s.select(offset)
    s.post("text", "x")
    if override:
        box = s.controls()["preview"]
        s.post("wheel", 0, -125, box["x"], box["y"])
        place = s.post("geometry")
    s.renderer(renderer)
    if follow and not override:
        wait_for("automatic navigation", lambda: s.post("geometry")["automatic"], 12)
    else:
        time.sleep(.64)
    g = settled(s)
    assert g["revision"] > place["revision"], (g, place)
    if follow and not override:
        assert g["page"] == page and g["marker"]["page_no"] == page, g
        frame = next(f for f in g["pages"] if f["page"] == page)
        x, y = (frame[k]+g["marker"][k]*g["scale"] for k in ("x", "y"))
        assert 3 < x < g["width"] - 3 and 20 < y < g["height"] - 28, (x, y, g)
    else:
        assert not g["marker"] and g["page"] == place["page"], (g, place)
        assert abs(g["top"] - place["top"]) < .1, (g, place)
    assert s.selection() == [offset+1, 0] and s.post("state")["pane"] == "source"
    assert s.source() == old[:offset] + "x" + old[offset:]


def check(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    key = "preview_follow_edits" if opts.interactive else "tex_preview_follow_edits"
    name = "follow.typ" if opts.interactive else "follow.tex"
    source = "\n#pagebreak()\n".join(
        f"#set page(width: 400pt, height: 1600pt, margin: 42pt)\n= Test page {i}\n\n#v(120pt)\nTarget paragraph.\n"
        for i in (1, 2, 3)) if opts.interactive else TALL
    with workspace(name, source, opts, profile=PROFILE) as s:
        s.renderer(renderer)
        if opts.interactive:
            toggle(s, key, False)
        s.post("focus", "preview")
        s.key("end")
        settled(s, 3)
        s.post("wheel", 0, -220)
        settled(s, 3)
        for n in (1, 2, 1):
            turn(s, n, renderer, False)
        if opts.capture:
            s.snapshot("preserve scroll")
        toggle(s, key, True)
        turn(s, 1, renderer, True, override=True)
        for n in (2, 3, 1):
            turn(s, n, renderer, True)
        if opts.capture:
            s.snapshot("follow current caret")
        if not opts.interactive:
            toggle(s, key, False)
        s.restore()
        s.renderer(renderer)
        assert s.path.read_text() == source == s.source()
    trace = (EVIDENCE / f"journey-{name}.log").read_text()
    assert "ui.preview.bounds" in trace
    print("PASS three retained positions, manual override, three automatic edits, keyboard focus and preference restoration", flush=True)


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
