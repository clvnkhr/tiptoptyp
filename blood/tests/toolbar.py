"""Style changes and anchored dividers in hidden, actually rendered editor windows."""
import argparse

from document import configure, wait_for, workspace
from settings_search import prefs, search
from window_alignment import frame_check, pixels

PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False,
           "titlebar_menus": True, "compact_layout_controls": True, "toolbar_style": "Icons",
           "independent_main_dividers": False}
SOURCE = "= The heat equation\n\nSolutions smooth out over time.\n\n$partial_t u = Delta u$\n"
EXPANDED = {"view.explorer", "view.code", "view.split", "view.preview", "view.panel"}


def change(s, title, key, value):
    s.key("cmd+,")
    assert search(s, title)["selected"] == title
    s.key("enter")
    if key == "toolbar_style":
        label = {"Icons": "Icons", "TextAndIcons": "Text and icons", "Text": "Text"}[value]
        at = next(item for item in s.post("controls")["controls"] if item["hint"] == label)
        s.post("click", at["x"], at["y"])
    else:
        s.key("space")
    wait_for(title, lambda: prefs(s).get(key) == value)
    s.key("cmd+w")


def hover_return(s, opts, controls):
    # Use native pointer events. Compare the whole control, including its
    # selected-state fill, so clearing hover cannot erase a pinned tab.
    def ink(at, label):
        shot = s.post("snapshot")
        data, w, _, k = pixels(opts.binary, shot)
        x = round((at["x"] - at["width"] / 2) * k)
        z = round((at["x"] + at["width"] / 2) * k)
        y = round((at["y"] - at["height"] / 2) * k)
        if opts.capture:
            print("Capture", label, shot["path"], flush=True)
        return b"".join(data[4*(row*w+x):4*(row*w+z)] for row in range(y, y+round(k*at["height"])))

    def move(at):
        s.post("window", "move", "editor", at["x"], at["y"])

    for name, leave in (("menu.file", "source"), ("tabs.select", "preview"), ("edit.find", "source"),
                        ("window.color", "source"), ("build.compile", "preview")):
        at = controls[name]
        move(controls[leave])
        before = ink(at, name+" normal")
        move(at)
        over = ink(at, name+" hover")
        assert over != before, name
        move(controls[leave])
        assert ink(at, name+" leave") == before, (name, leave)
    print("PASS menu, tab, Find, logo and PDF restore their exact pre-hover pixels", flush=True)


def test(opts):
    frames = []
    with workspace("Toolbar.typ", SOURCE, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")

        def capture(title):
            controls = s.post("controls")["controls"]
            event = s.post("snapshot")
            width = event["frame"]["size"][0]
            title_items = sorted((c for c in controls if c["y"] < 32), key=lambda c: c["x"])
            left = 85
            for item in title_items:
                assert item["x"] - item["width"]/2 >= left - .6, (left, item, title)
                left = item["x"] + item["width"]/2
            assert left <= width and "tabs.select" in s.controls()
            save = s.controls()["build.compile"]
            menu = s.controls()["build.options"]
            gap = menu["x"] - save["x"] - (menu["width"] + save["width"]) / 2
            assert 0 <= gap <= 2 and save["y"] == menu["y"], (title, save, menu)
            assert save["hint"].startswith("Save PDF")
            frames.append((dict(event, label=title), controls, ""))

        def split():
            return s.controls()["split.preview"]["x"]

        def drag(target, delta):
            at = s.controls()[target]
            x, y = at["x"], at["y"]
            s.post("pointer", "down", x, y)
            for i in range(1, 7):
                s.post("pointer", "move", x + i * delta / 6, y)
            s.post("pointer", "up", x + delta, y)
            assert abs(s.controls()[target]["x"] - x - delta) <= 2
        s.post("resize", 1536, 810)
        capture("icons")
        compact = s.controls()
        hover_return(s, opts, compact)
        assert "view.layout" in compact and "menu.file" in compact and compact["edit.find"]["width"] < 32
        change(s, "Show menus in title bar", "titlebar_menus", False)
        assert "menu.file" not in s.controls()
        change(s, "Compact layout controls", "compact_layout_controls", False)
        assert EXPANDED <= s.controls().keys() and "view.layout" not in s.controls()
        change(s, "Toolbar style", "toolbar_style", "Text")
        text = s.controls()["edit.find"]["width"]
        assert text > compact["edit.find"]["width"]
        capture("text-layout")
        change(s, "Toolbar style", "toolbar_style", "TextAndIcons")
        assert s.controls()["edit.find"]["width"] > text
        capture("labels-layout")
        original = split()
        s.button("view.explorer")
        assert abs(split() - original) > 50
        s.button("view.explorer")
        change(s, "Independent dividers", "independent_main_dividers", True)
        for label in ("visible", "hidden", "hidden-again"):
            x = split()
            if label != "visible":
                s.button("view.code" if label == "hidden" else "view.preview")
                assert "split.preview" not in s.controls()
            s.button("view.explorer")
            if label != "visible":
                s.button("view.split")
            assert abs(split() - x) < 1
            s.button("view.explorer")
            assert abs(split() - x) < 1
        drag("split.sidebar", 55)
        assert abs(split() - original) < 1
        drag("split.preview", -70)
        assert abs(split() - original + 70) <= 2
        s.button("view.explorer")
        assert abs(split() - original + 70) <= 2
        s.button("view.explorer")
        s.post("resize", 650, 640)
        assert "view.layout" in s.controls() and not EXPANDED.intersection(s.controls())
        capture("narrow-fallback")
        s.post("resize", 1536, 810)
        assert abs(split() - original + 70) <= 2
        assert EXPANDED <= s.controls().keys() and s.controls()["edit.find"]["width"] > text
        change(s, "Toolbar style", "toolbar_style", "Icons")
        change(s, "Show menus in title bar", "titlebar_menus", True)
        capture("icons-layout")
        assert s.source() == s.path.read_text() == SOURCE
    frame_check(opts, frames, "toolbar")
    print("PASS all toolbar styles, layout buttons, responsive fallback and split anchoring across modes")


if __name__ == "__main__":
    test(configure(argparse.ArgumentParser()))
