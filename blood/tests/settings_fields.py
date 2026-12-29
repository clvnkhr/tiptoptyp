"""Window-local query editing and IME geometry in the nonmodal Settings pane."""
import argparse

from document import configure, workspace, wait_for
from packages import open_browser, sample

SOURCE = "= Fields\n\nLeave this selection alone.\n"
PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}


def exercise(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    theme = "ocean-light" if opts.interactive else "forest-dark"
    with workspace("Preferences.typ", SOURCE, opts, sample(), profile=PROFILE, extra=("--ui-theme", theme)) as s:
        s.renderer(engine)
        s.select(2, 6)
        before = s.selection()

        def check(label, name):
            box = s.controls()[name]

            def position(start, end):
                ime = s.post("ime")
                assert ime["enabled"] and ime["selection"] == [start, end], (label, ime)
                assert box["x"] - box["width"] / 2 < ime["x"] < box["x"] + box["width"] / 2, ime
                assert abs(box["y"] - ime["y"] - ime["height"] * 0.5) < 1, (box, ime)
                return ime["x"], box["y"]

            s.key("cmd+f")
            s.post("text", "interface 👩‍💻")
            end = position(15, 15)
            s.key("left")
            position(10, 10)
            s.key("cmd+left")
            left = position(0, 0)
            s.key("alt+right")
            right = position(9, 9)
            s.post("pointer", "down", *right)
            s.post("pointer", "move", *left)
            s.post("pointer", "up", *left)
            position(0, 9)
            s.post("preedit", "日本語", 3)
            x, _ = position(0, 9)
            assert left[0] < x < right[0] and s.post("ime")["composing"]
            if opts.capture:
                s.snapshot(label + " composing")
            s.post("preedit", "", 0)
            s.post("commit", "日")
            position(1, 1)
            s.key("cmd+z")
            position(0, 9)
            s.key("cmd+c")
            assert s.post("clipboard")["clipboard"] == "interface"
            s.post("click", *left)
            position(0, 0)
            s.post("click", *end, "shift")
            position(0, 15)
            s.key("cmd+z")
            position(0, 0)
            s.key("cmd+shift+z")
            position(15, 15)
            s.post("pointer", "down", *left)
            s.key("cmd+a")
            s.post("pointer", "up", *right)
            position(0, 15)
            s.post("preedit", "に", 3)
            assert s.post("ime")["composing"]
            s.post("window", "deactivate")
            s.post("window", "activate", "settings")
            assert not s.post("ime")["composing"]
            position(0, 15)
            s.key("cmd+c")
            assert s.post("clipboard")["clipboard"] == "interface 👩‍💻"
            assert s.source() == SOURCE and s.selection() == before
            print("PASS", engine, label, "grapheme measurement, preedit, Shift, undo, late release and blur", flush=True)

        s.key("cmd+,")
        wait_for("Settings", lambda: s.focused("Settings"))
        check("Settings", "settings.search")
        s.key("backspace")
        s.post("text", "theme")
        s.button("settings.help")
        check("Help", "settings.search")
        s.button("settings.json")
        check("JSON Find", "settings.json.find")
        s.key("cmd+w")
        open_browser(s)
        check("Packages", "packages.search")
        s.key("cmd+w")
        assert s.source() == SOURCE and s.selection() == before


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
