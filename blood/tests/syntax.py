"""Exercise Typst syntax editing through private native events and the offscreen Metal renderer."""
import argparse
import json
from pathlib import Path
import tempfile

from document import configure, opened, workspace, wait_for
from menus import point
from settings_search import prefs
from sticky import scroll, strip, units
from window_alignment import PROFILE, frame_check, pixels
from window_input import click, control

TEXT = "= A new chapter\n\n#let title = \"LaTeX\"\n" + "Example 🍎.\n" * 100
GREEN = dict(r=9, g=238, b=16, a=255)
RED = dict(r=252, g=12, b=25, a=255)


def style(s):
    return s.post("syntax")["syntax"]


def capture(s, frames, name, heading="syntax"):
    event = s.post("snapshot")
    frames.append((dict(event, label=name), s.post("controls")["controls"], heading))
    return event


def start(s):
    s.key("cmd+,")
    wait_for("Settings", lambda: s.focused("Settings"))
    click(s, "settings", control(s, "Typst syntax"))
    assert s.focused("Settings") and not s.post("state")["modal"]
    assert style(s)["role"] == "plain"


def independent_input(opts, frames):
    with workspace("SyntaxInput.typ", TEXT, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        editor = s.controls()["source"]
        owner = s.post("state")["owner"]
        start(s)
        click(s, "settings", s.controls()["syntax.role.comment"])
        point(s, "syntax.foreground")
        s.post("text", "#abcd")
        capture(s, frames, "comment-color")
        click(s, "editor", editor, "right")
        assert any(w.get("menu") == "Editor actions" for w in s.post("windows")["windows"])
        s.post("window", "key", "editor", "escape")
        s.post("window", "key", "editor", "cmd+n")
        current = s.post("state")
        assert current["owner"] != owner and len(current["chrome"]["tabs"]) == 2
        assert style(s)["editing"] == "foreground"
        s.key("escape")
        assert not style(s)["editing"] and not style(s)["style"]
        s.key("escape")
        assert style(s) is None
        s.key("cmd+w")
        s.post("frame")
        assert len(s.post("state")["chrome"]["tabs"]) == 2
        s.key("cmd+w")
        assert s.source() == TEXT and s.post("state")["owner"] == owner
        assert "typst_overrides" not in prefs(s)
        print("PASS right-click and new tab while Customize is open, cancel, no delayed action or write", flush=True)


def check_style(s, frames):
    start(s)
    point(s, "syntax.role.heading")
    capture(s, frames, "heading")
    point(s, "syntax.background")
    s.post("text", "#XYZ")
    assert not style(s)["valid"] and "syntax.apply" not in s.controls()
    s.key("return")
    assert style(s)["editing"] == "background"
    s.key("cmd+a")
    s.post("text", "#FC0C19")
    assert style(s)["valid"]
    point(s, "syntax.apply")
    assert style(s)["style"]["background"] == RED
    point(s, "syntax.foreground")
    point(s, "syntax.preset.link")
    r = s.controls()["syntax.channel.a"]
    for event, delta in [("down", -.1), ("move", .25), ("up", .25)]:
        s.post("pointer", event, r["x"] + r["width"]*delta, r["y"])
    s.key("return")
    assert style(s)["style"]["foreground"]["a"] == 191
    point(s, "syntax.foreground")
    point(s, "syntax.default")
    assert "foreground" not in style(s)["style"]
    point(s, "syntax.weight")
    s.post("text", "1050")
    assert not style(s)["valid"]
    point(s, "syntax.preset.400")
    s.key("return")
    for name in ("italic.on", "underline.on", "strikethrough.off"):
        point(s, "syntax.flag."+name)
    light = dict(background=RED, weight=400, italic=True, underline=True, strikethrough=False)
    assert style(s)["style"] == light
    point(s, "syntax.dark")
    assert style(s)["style"] == {"background": GREEN}
    point(s, "syntax.background")
    s.post("text", "#ef48")
    point(s, "syntax.apply")
    assert style(s)["style"]["background"] == dict(r=238, g=255, b=68, a=136)
    point(s, "syntax.background")
    s.post("text", "09ee10")
    s.key("return")
    point(s, "syntax.reset.all")
    capture(s, frames, "reset-dark-question")
    point(s, "syntax.cancel")
    assert style(s)["style"]["background"] == GREEN
    s.key("left")
    assert style(s)["style"] == light
    s.key("cmd+w")
    assert s.source() == TEXT
    return light


def verify_editor(s, opts, frames, mode):
    s.select(units(TEXT))
    scroll(s, 0)
    h = s.post("editor")["lineHeight"]
    box = s.controls()["source"]
    def top(name):
        image = pixels(opts.binary, capture(s, frames, name, ""))
        return strip(image, box, 0, h)
    part = top(mode+"-source")
    colors = [part[i:i+3] for i in range(0, len(part), 4)]
    red = sum(r>220 and g<52 and b<56 for r, g, b in colors)
    green = sum(g>200 and r<51 and b<52 for r, g, b in colors)
    assert (red>1000 and green==0) if mode=="light" else (green>1000 and red==0), (red, green)
    assert scroll(s, h*5)[0]["line"] == 1
    assert top(mode+"-pinned") == part
    print("PASS", mode, "persisted syntax, exact Metal source and sticky pixels", red, green, flush=True)

def persist(opts, frames):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with tempfile.TemporaryDirectory(prefix="ttt style test ") as folder:
        root = Path(folder).resolve()
        path = root / "Styles.typ"
        path.write_text(TEXT)
        (root / "prefs").mkdir()
        dark = dict(heading={"background": GREEN}, comment={"italic": False})
        profile = dict(PROFILE, typst_overrides={"dark": {"styles": dark}})
        (root / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(profile)}))
        with opened(path, opts, root) as s:
            s.renderer(renderer)
            light = check_style(s, frames)
            assert prefs(s)["typst_overrides"] == {"light": {"styles": {"heading":light}}, "dark": {"styles":dark}}
            verify_editor(s, opts, frames, "light")
            s.key("cmd+,")
            s.button("Dark")
            s.key("cmd+w")
            wait_for("dark profile", lambda: prefs(s)["interface_theme"] == "Dark")
        with opened(path, opts, root) as s:
            s.renderer(renderer)
            verify_editor(s, opts, frames, "dark")
            start(s)
            point(s, "syntax.role.heading")
            assert style(s)["mode"] == "dark" and style(s)["style"]["background"] == GREEN
            point(s, "syntax.foreground")
            capture(s, frames, "dark-heading-color")
            s.key("escape")
            point(s, "syntax.reset")
            assert not style(s)["style"]
            wait_for("saved role reset", lambda: prefs(s)["typst_overrides"]["dark"]["styles"] == {"comment":{"italic":False}})
            point(s, "syntax.reset.all")
            point(s, "syntax.confirm")
            wait_for("saved dark reset", lambda: prefs(s)["typst_overrides"]["dark"]["styles"] == {})
            assert prefs(s)["typst_overrides"]["light"]["styles"]["heading"] == light
            s.post("resize",360,280)
            point(s, "syntax.roles")
            s.post("text","math parentheses")
            capture(s, frames, "compact-styles")
            s.key("return")
            assert style(s)["role"] == "math_grouping_parens"
            s.post("wheel",0,500)
            point(s, "syntax.flag.underline.on")
            assert style(s)["style"] == {"underline": True}
            s.key("escape")
            s.key("cmd+w")
            assert path.read_text() == s.source() == TEXT
            print("PASS RGBA and weight drafts, flags, role and side resets, compact dropdown and restart", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    group = []
    independent_input(options, group)
    persist(options, group)
    frame_check(options, group, "syntax")
