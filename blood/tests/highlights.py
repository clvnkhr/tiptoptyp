"""Edit and render literal highlights through the actual Settings surface."""
import argparse
import json
from pathlib import Path
import tempfile

from document import configure, opened, wait_for
from menus import point
from settings_search import prefs, search
from sticky import scroll, strip, units
from syntax import capture, style
from window_alignment import PROFILE, frame_check, pixels
from window_input import click

TEXT = "= Review this chapter\n\nTODO: check notation.\nFIXME: the last line.\n" + "Some text.\n"*100
BACKGROUND = dict(r=252, g=12, b=25, a=255)


def start(s):
    s.key("cmd+,")
    wait_for("Settings", lambda: s.focused("Settings"))
    assert search(s, "Custom highlighting rules")["selected"] == "Custom highlighting rules"
    s.button("Custom highlighting rules")
    assert s.focused("Settings") and not s.post("state")["modal"]
    assert style(s) is not None


def close(s):
    point(s, "syntax.back")
    assert style(s) is None
    s.key("cmd+w")
    assert not s.focused("Settings")
    assert s.source() == s.path.read_text() == TEXT


def editor(s, opts, frames, tag, on):
    s.select(units(TEXT))
    scroll(s, 0)
    h = s.post("editor")["lineHeight"]
    box = s.controls()["source"]
    def ink(label):
        return strip(pixels(opts.binary, capture(s, frames, label, "")), box, 0, h)
    row = ink(tag + "-source")
    red = sum(row[j] > 220 and row[j+1] < 55 and row[j+2] < 55 for j in range(0, len(row), 4))
    assert (red > 1000 if on else red == 0), (tag, red)
    assert scroll(s, h*6)[0]["line"] == 1
    assert ink(tag + "-sticky") == row
    print("PASS", tag, "rendered rule, exact sticky row and untouched file", red, flush=True)


def exercise(opts):
    frames = []
    with tempfile.TemporaryDirectory(prefix="ttt highlights ") as tmp:
        root = Path(tmp).resolve()
        path = root / "Highlights.typ"
        path.write_text(TEXT)
        profile = dict(PROFILE, interface_theme="Dark" if opts.interactive else "Light")
        (root / "prefs").mkdir()
        (root / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(profile)}))
        with opened(path, opts, root) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            editor_area = s.controls()["source"]
            start(s)
            assert style(s)["text"] == "TODO:" and style(s)["count"] == 2
            assert style(s)["style"] == {"weight": 700, "underline": True}
            capture(s, frames, "defaults")
            point(s, "highlight.add")
            s.post("text", "x"*257)
            assert not style(s)["valid"] and "syntax.apply" not in s.controls()
            s.key("return")
            assert style(s)["editing"] == "add"
            click(s, "editor", editor_area, "right")
            assert any(w.get("menu") == "Editor actions" for w in s.post("windows")["windows"])
            s.post("window", "key", "editor", "escape")
            s.key("escape")
            assert not style(s)["editing"] and "highlight_rules" not in prefs(s)
            point(s, "highlight.add")
            s.post("text", "🌎 apply")
            for side in ("light", "dark"):
                point(s, "syntax."+side)
                assert style(s)["editing"] == "add" and style(s)["mode"] == side
            capture(s, frames, "add")
            point(s, "syntax.apply")
            assert style(s)["text"] == "🌎 apply" and style(s)["index"] == 2
            point(s, "highlight.text")
            s.post("text", "Review")
            s.key("return")
            assert style(s)["text"] == "Review"
            point(s, "syntax.background")
            s.post("text", "#FC0C19")
            point(s, "syntax.apply")
            point(s, "syntax.foreground")
            s.post("text", "#FFF9")
            assert style(s)["valid"]
            point(s, "syntax.apply")
            point(s, "syntax.weight")
            point(s, "syntax.preset.400")
            s.key("return")
            for key in ("italic.on", "underline.off", "strikethrough.on"):
                point(s, "syntax.flag."+key)
            expected = dict(foreground=dict(r=255,g=255,b=255,a=153), background=BACKGROUND,
                            weight=400, italic=True, underline=False, strikethrough=True)
            assert style(s)["style"] == expected, style(s)
            point(s, "syntax.flag.italic.default")
            assert "italic" not in style(s)["style"]
            point(s, "syntax.flag.italic.on")
            assert style(s)["style"] == expected
            for side in ("dark", "light"):
                point(s, "syntax."+side)
                assert style(s)["mode"] == side and style(s)["style"] == expected
                capture(s, frames, side + "-preview")
            saved = prefs(s)["highlight_rules"]
            assert len(saved) == 3 and saved[-1] == dict(text="Review", enabled=True, style=expected)
            assert "typst_overrides" not in prefs(s) and prefs(s)["interface_theme"] == profile["interface_theme"]
            close(s)
            editor(s, opts, frames, "enabled", True)
        with opened(path, opts, root) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            editor(s, opts, frames, "restart", True)
            start(s)
            s.post("resize", 360, 280)
            point(s, "syntax.roles")
            s.post("text", "Review")
            s.key("return")
            assert style(s)["index"] == 2 and style(s)["style"] == expected
            capture(s, frames, "compact")
            point(s, "highlight.enabled")
            assert not style(s)["enabled"] and not prefs(s)["highlight_rules"][-1]["enabled"]
            s.post("wheel", 0, 600)
            capture(s, frames, "compact-end")
            point(s, "highlight.remove")
            s.key("escape")
            assert style(s)["count"] == 3 and not style(s)["enabled"]
            close(s)
            editor(s, opts, frames, "disabled", False)
            start(s)
            s.post("resize", 730, 560)
            point(s, "syntax.role.rule.2")
            point(s, "syntax.reset")
            assert not style(s)["style"] and not style(s)["enabled"]
            for count in (2, 1, 0):
                point(s, "highlight.remove")
                point(s, "syntax.confirm")
                assert style(s)["count"] == count
            wait_for("remove last rule", lambda: prefs(s).get("highlight_rules") == [])
            capture(s, frames, "empty")
            point(s, "highlight.add")
            s.key("escape")
            point(s, "syntax.reset.all")
            point(s, "syntax.cancel")
            assert style(s)["count"] == 0
            point(s, "syntax.reset.all")
            point(s, "syntax.confirm")
            assert style(s)["count"] == 2, (style(s), prefs(s)["highlight_rules"])
            wait_for("restore default rules", lambda: prefs(s).get("highlight_rules") == saved[:2])
            close(s)
            print("PASS default, add, edit, disable, reset, remove, cancel, empty and restore without a modal", flush=True)
    frame_check(opts, frames, "highlights")


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
