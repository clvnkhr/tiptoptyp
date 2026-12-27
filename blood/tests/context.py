"""Cascading Convert to, shortcut baselines and hover stability in actual Metal frames."""
import argparse

from document import configure, workspace
from equations import DOC, END, CONFIG
from menus import menu, point, closed
from window_alignment import pixels, frame_check


# Convert sRGB channels back to linear intensities before estimating coverage.
LINEAR = [v/12.92 if v <= .04045 else ((v+.055)/1.055)**2.4 for v in (i/255 for i in range(256))]


def glyphs(img, control, key):
    data, w, _, scale = img
    x, y = control["x"], control["y"]
    a = round((x - control["width"]/2 + 7) * scale)
    b = round((x + control["width"]/2 - 8) * scale)
    left, right = (b - 59*scale, b) if key else (a, b - 78*scale)
    top, bottom = round((y-11)*scale), round((y+11)*scale)
    # Measure ink relative to each row's background. Selecting a row changes
    # the fill under antialiased text but must never move the type.
    bg = LINEAR[data[(top*w+a)*4+1]]
    ink = {(i, j): abs(LINEAR[data[(j*w+i)*4+1]] - bg)
           for i in range(left, right) for j in range(top, bottom)}
    peak = max(ink.values())
    assert peak > .12
    return {pt for pt, shade in ink.items() if shade > peak*.5}


def hover(s, name):
    c = s.controls()[name]
    s.post("hover", c["x"], c["y"])
    return c


def check(opts):
    src = DOC + r"Before \((α)\)  , after." + END
    profile = {**CONFIG, "interface_theme": "Dark", "floating_status_history": False,
               "dark_theme": {"source": "builtin", "value": "forest-dark"}}
    frames = []
    with workspace("Hover.tex", src, opts, profile=profile) as s:
        s.renderer("PDFium")
        s.select(src.index("α"))
        s.post("context")
        parent = menu(s, "Editor actions")

        def capture(name):
            snap = s.post("snapshot")
            frames.append((dict(snap, label=name), s.post("controls")["controls"], ""))
            return snap

        paste = "context.edit.paste"
        quick = "context.edit.tex_quick_fix"
        branch = "context.editor.convert_math"
        last = "context.convert.equation*"
        hover(s, paste)
        a = pixels(opts.binary, capture("paste"))
        hover(s, quick)
        b = pixels(opts.binary, capture("quick-fix"))
        for name in (paste, quick, "context.edit.select_all", "context.editor.definition"):
            control = s.controls()[name]
            label = glyphs(b, control, False)
            key = glyphs(b, control, True)
            assert abs(max(y for _, y in label) - max(y for _, y in key)) <= 2, name
            for part in (False, True):
                old = glyphs(a, control, part)
                new = glyphs(b, control, part)
                assert len(old ^ new) < .045 * len(old), (name, part, len(old ^ new), len(old))
        print("PASS four shortcut baselines and stable glyph positions under hover", flush=True)

        start = hover(s, branch)
        child = menu(s, "Convert math")
        assert child["anchor"] == parent["bounds"] and child["count"] == 7
        assert s.controls()[branch] == start and not child["selected"]
        end = s.controls()[last]
        for j in range(1, 17):
            s.post("hover", *[start[k] + (end[k]-start[k])*j/16 for k in ("x", "y")])
            assert s.post("menu")["menu"]["title"] == "Convert math"
        assert menu(s, "Convert math")["selected"] == "equation*"
        capture("hover-convert")
        point(s, last, "down")
        point(s, "context.convert.gather", "up")
        assert s.source() == src
        hover(s, paste)
        assert menu(s, "Editor actions")["selected"] == "edit.paste"
        assert last not in s.controls()
        hover(s, branch)
        s.key("escape")
        assert menu(s, "Editor actions")["selected"] == "editor.convert_math"
        s.key("right")
        assert menu(s, "Convert math")["selected"] == "switch"
        s.key("down")
        assert menu(s, "Convert math")["selected"] == "align"
        s.key("left")
        menu(s, "Editor actions")
        hover(s, branch)
        point(s, "context.convert.switch")
        closed(s)
        assert s.source() == src.replace(r"\((α)\)  ,", r"\[(α),\]")
        s.key("cmd+z")
        assert s.source() == src
        print("PASS hover, diagonal entry, mismatched release, arrows, escape, click and undo", flush=True)

        s.post("resize", 640, 400)
        s.select(src.index("α"))
        s.post("context")
        hover(s, branch)
        small = menu(s, "Convert math")
        x, _, width, _ = small["bounds"]
        left, _, wide, _ = small["anchor"]
        assert x+width < left or x > left+wide
        capture("compact-convert")
        end = s.controls()[last]
        point(s, last, "down")
        s.post("window", "deactivate")
        s.post("window", "activate")
        s.post("pointer", "up", end["x"], end["y"])
        closed(s)
        assert s.source() == s.path.read_text() == src
        print("PASS bounded compact submenu, deactivation and late release", flush=True)
    frame_check(opts, frames, "context")


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
