"""Typst document fonts via private mouse and keyboard events, folds and tab changes."""
import argparse
import subprocess
from document import configure, workspace, wait_for
from menus import closed, menu, point
from scenes import standalone
from sticky import units
from window_alignment import pixels

SOURCE = """= First 🍎
Hidden line one
Another line
= 文稿
#set text(font: "Georgia", size: 11pt)
A few words in the selected typeface.
#text(font: "Georgia")[Local formatting]
"""
OPTIONS = {"auto_save": False, "ltex": {"enabled": False}, "floating_status_history": False}


def region(image, bounds):
    data, w, h, scale = image
    x, y, width, height = bounds
    left, right = round(x * scale), round((x + width) * scale)
    top, bottom = round(y * scale), round((y + height) * scale)
    assert 0 <= left < right <= w and 0 <= top < bottom <= h
    return b"".join(data[(j*w+left)*4:(j*w+right)*4] for j in range(top, bottom))


def exercise(opts):
    theme = "forest-dark" if opts.interactive else "ocean-light"
    with workspace("Font.typ", SOURCE, opts, files={"Next.typ": "= Another tab\n"},
                   profile=OPTIONS, extra=("--ui-theme", theme)) as s:
        renderer = "Tinymist" if opts.interactive else "PDFium"
        s.renderer(renderer)
        original = s.post("source")["revision"]
        tickets = set()

        def choose(needle, method):
            displayed = s.post("display")["display"]
            s.select(units(displayed[:displayed.index(needle)]) + (1 if needle == "font" else 0))
            if method == "right":
                ime = s.post("ime")
                s.post("window", "click", "editor", ime["x"], ime["y"] + 7, "right")
            else:
                s.key("shift+f10")
            drop = menu(s, "Document font")
            assert drop["action"] == "workflow.document_font" and drop["selected"] == "Georgia", drop
            assert drop["count"] > 10 and drop["ticket"] and drop["ticket"] not in tickets
            assert len(s.post("windows")["windows"]) == 1
            tickets.add(drop["ticket"])
            return drop

        drop = choose("font", "right")
        if opts.capture:
            s.snapshot("Right-click document font")
        a = s.post("snapshot")
        item = s.controls()["menu.item.Gill Sans"]
        s.post("hover", item["x"], item["y"])
        assert menu(s, "Document font")["selected"] == "Gill Sans"
        x, y, width, _ = drop["bounds"]
        strip = (x + 8, y + 48, width - 16, 38)
        assert region(pixels(opts.binary, a), strip) != region(pixels(opts.binary, s.post("snapshot")), strip)
        s.key("escape")
        closed(s)
        assert s.source() == SOURCE and s.post("source")["revision"] == original
        drop = choose("Georgia", "key")
        if opts.capture:
            driven = s.post("snapshot")
            named = dict(driven, path=standalone(opts, theme, "document-font-selector", s.path))
            print("Capture Document font", named["path"], driven["path"], flush=True)
            assert region(pixels(opts.binary, named), drop["bounds"]) == region(pixels(opts.binary, driven), drop["bounds"])
            print("PASS standalone selector matches the keyboard-opened dropdown in raw Metal pixels")
        s.post("text", "Menlo")
        assert menu(s, "Document font")["selected"] == "Menlo"
        s.key("enter")
        closed(s)
        changed = SOURCE.replace("Georgia", "Menlo", 1)
        assert s.source() == changed and s.selection() == [units(changed[:changed.index("Menlo") + 5]), 0]
        s.renderer(renderer)
        s.key("cmd+z")
        assert s.source() == SOURCE
        s.key("cmd+shift+z")
        assert s.source() == changed
        s.key("cmd+z")
        s.select(units(SOURCE[:SOURCE.rindex("font")]))
        s.post("context")
        assert s.menu_open("Editor actions")
        s.key("escape")
        s.select(0)
        s.trigger("editor.toggle_fold")
        assert "…" in s.post("display")["display"]
        choose("font", "right")
        s.post("text", "Libertinus Serif")
        assert menu(s, "Document font")["selected"] == "Libertinus Serif"
        point(s, "menu.item.Libertinus Serif")
        assert s.source() == SOURCE.replace("Georgia", "Libertinus Serif", 1)
        s.key("cmd+z")
        assert s.source() == s.path.read_text() == SOURCE
        s.trigger("editor.expand_all")
        print("PASS right click, hover sample, keyboard selection, fold projection, one undo, redo and local text exclusion")
        s.post("open", str(s.path.with_name("Next.typ")))
        wait_for("next tab", lambda: s.focused("Next.typ"))
        s.key("ctrl+shift+tab")
        wait_for("back to source", lambda: s.focused("Font.typ"))
        for reason in ("deactivate", "resize", "switch"):
            choose("font", "key")
            s.post("text", "Menlo")
            target = s.controls()["menu.item.Menlo"]
            point(s, "menu.item.Menlo", "down")
            if reason == "deactivate":
                s.post("window", "deactivate")
                s.post("window", "activate")
            elif reason == "resize":
                s.post("resize", 840, 501)
            else:
                s.key("ctrl+shift+tab")
                wait_for("switched before release", lambda: s.focused("Next.typ"))
            closed(s)
            s.post("pointer", "up", target["x"], target["y"])
            if reason == "switch":
                assert s.source() == "= Another tab\n"
                s.key("ctrl+shift+tab")
                wait_for("first tab", lambda: s.focused("Font.typ"))
            assert s.source() == s.path.read_text() == SOURCE
        print("PASS no stale font edit after deactivation, resize or tab switch")
        if opts.capture:
            result = subprocess.run([opts.binary, "--ui-snapshot-scene", "document-font-selector",
                                     "--ui-screenshot-exit", s.path.with_name("Next.typ")],
                                    text=True, capture_output=True, timeout=25)
            assert result.returncode == 1 and "Viewport capture failed" in result.stderr and not result.stdout.strip()


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
