"""Drive the Blood UI canvas without sending mouse events to the desktop."""
import argparse
from document import configure, wait_for, workspace

TRIANGLE = [(-25, -84), (75, 106), (-70, 106), (-25, -84)]


def draw(s, points):
    rect = s.controls()["ink.surface"]
    scale = min(rect["width"], rect["height"]) / 224
    xy = [coord for a, b in points for coord in (rect["x"] + a * scale, rect["y"] + b * scale)]
    s.post("stroke", *xy)


def recognized(s, count=1):
    def inspect():
        status = s.post("drawing")
        assert not status["failure"], status
        return status["strokes"] == count and not status["working"] and status["choices"]
    wait_for("local symbol ranking", inspect)
    return s.post("drawing")["choices"]


def drawing(opts):
    source = "= Drawing\n\n$  $\n"
    with workspace("ink.typ", source, opts) as s:
        s.select(source.index("$") + 2)
        s.trigger("editor.handwriting")
        box = s.controls()["ink.surface"]
        draw(s, TRIANGLE)
        rows = recognized(s)
        assert rows[0]["insert"] == "Delta", rows
        assert box == s.controls()["ink.surface"]
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        if opts.capture:
            s.snapshot("Draw symbol")
        s.post("wheel", 0, 60, box["x"], box["y"])
        assert "ink.result.0" not in s.controls()
        s.post("wheel", 0, -200, box["x"], box["y"])
        assert "ink.result.0" in s.controls()
        s.trigger("view.explorer")
        assert "ink.surface" not in s.controls() and not s.post("drawing")["choices"]
        s.trigger("view.explorer")
        s.post("resize", 1100, 750)
        assert rows == recognized(s)
        s.button("ink.result.0")
        assert s.source() == source.replace("$  $", "$ Delta $")
        s.key("cmd+z")
        assert s.source() == source
        draw(s, [(-65, 20), (52, 20)])
        draw(s, [(-10, -43), (-10, 45)])
        s.button("ink.clear")
        assert s.post("drawing")["strokes"] == 0
        s.button("ink.undo")
        recognized(s, 3)
        s.button("ink.redo")
        assert not s.post("drawing")["choices"] and not s.post("drawing")["working"]
        draw(s, TRIANGLE)
        s.button("ink.engine")
        wait_for("inline engine selector", lambda: s.menu_open("Handwriting recognition"))
        menu = s.post("menu")["menu"]
        assert menu["action"] == "ink.engine" and menu["count"] == 2 and len(s.post("windows")["windows"]) == 1
        assert abs(menu["anchor"][1] + menu["anchor"][3] / 2 - s.controls()["ink.engine"]["y"]) < 1
        if opts.capture:
            s.snapshot("Engine selector")
        s.post("text", "detypify")
        s.key("enter")
        wait_for("engine change", lambda: s.post("drawing")["engine"] == "detypify")
        choices = recognized(s)
        s.button("ink.result.0")
        assert choices[0]["insert"] in s.source()
        s.key("cmd+z")
        s.button("ink.clear")
        s.button("shelf.8")
        assert "ink.surface" not in s.controls()
        assert s.source() == source
    print("PASS Typst symbol names, resize, stroke history, supersession, clear and engine change", flush=True)


def overlay(opts):
    text = "= Notes\n\n$  $"
    with workspace("overlay.typ", text, opts, profile={"ltex": {"enabled": False}, "floating_status_history": False},
                   extra=("--ui-theme", "forest-dark" if opts.interactive else "ocean-light")) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(text.index("$")+2)
        s.trigger("editor.handwriting")
        s.post("resize", 955, 480)
        box = s.controls()["ink.surface"]
        top = box["y"]-box["height"]/2
        engine = s.controls()["ink.engine"]
        assert 0 <= top-engine["y"]-engine["height"]/2 < 3 and box["height"] > 300, box
        draw(s, TRIANGLE)
        recognized(s)
        item = s.controls()["ink.result.0"]
        assert top < item["y"] < top+24 and box["x"] < item["x"] < box["x"]+box["width"]/2
        x, y = item["x"], item["y"]
        s.post("pointer", "down", x, y)
        s.post("pointer", "move", x-67, y+64)
        assert s.source()==text and "ink.pending" in s.controls() and "ink.result.0" not in s.controls()
        assert not s.post("drawing")["choices"]
        if opts.capture:
            s.snapshot("Draw through pending labels")
        s.post("pointer", "up", x-84, y+72)
        assert s.post("drawing")["strokes"]==2
        rows = recognized(s, 2)
        assert s.controls()["ink.surface"] == box
        if opts.capture:
            s.snapshot("Draw overlay")
        pick = s.controls()["ink.result.0"]
        s.post("click", pick["x"], pick["y"])
        assert rows[0]["insert"] in s.source()
        s.key("cmd+z")
        s.button("ink.clear")
        assert "ink.pending" not in s.controls() and s.controls()["ink.surface"] == box
        assert s.source() == s.path.read_text() == text
    print("PASS full pad, draw through the result, retain disabled labels, tap new result and clear", flush=True)


def tex(opts):
    source = "\\documentclass{article}\n\\begin{document}\n$  $\n\\end{document}\n"
    with workspace("ink.tex", source, opts, profile={"tex": {"build_enabled": False}}) as s:
        s.trigger("editor.handwriting")
        s.select(source.index("$") + 2)
        draw(s, [(-103, 0), (97, 0)])
        draw(s, [(-3, -100), (-3, 100)])
        choices = recognized(s, 2)
        result = choices[0]
        assert result["insert"] == "\\Cross" and result["package"] == "marvosym", choices
        s.button("ink.result.0")
        assert "$ \\Cross $" in s.source() and "\\usepackage{marvosym}" in s.source()
        s.key("cmd+z")
        assert s.source() == source
        s.key("cmd+n")
        assert not any(choice["insert"] == "\\Cross" for choice in recognized(s, 2))
        s.key("cmd+w")
        assert recognized(s, 2)[0]["insert"] == "\\Cross"
        s.button("ink.clear")
        assert not s.post("drawing")["choices"]
    print("PASS TeX symbol plus package as one undo step, document departure and recovery", flush=True)


def mixed(opts):
    source = '#import "@preview/mitex:0.2.7": mi\n#mi("x") after\n'
    with workspace("ink-mixed.typ", source, opts) as s:
        s.button("editor.toggle_tex_mode")
        visible = s.post("display")["display"]
        s.select(visible.index("$x$") + 2)
        s.trigger("editor.handwriting")
        draw(s, [(-103, 0), (97, 0)])
        draw(s, [(-3, -100), (-3, 100)])
        assert recognized(s, 2)[0]["insert"] == "\\Cross"
        s.select(visible.index("after"))
        assert not any(choice["insert"] == "\\Cross" for choice in recognized(s, 2))
        s.select(visible.index("$x$") + 2)
        assert recognized(s, 2)[0]["insert"] == "\\Cross"
        s.button("ink.result.0")
        assert "x\\Cross" in s.post("display")["display"]
        assert "usepackage" not in s.source()
        s.key("cmd+z")
        assert s.source() == source
    print("PASS switching TeX and Typst results on caret movement in one document", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    drawing(options)
    overlay(options)
    tex(options)
    mixed(options)
