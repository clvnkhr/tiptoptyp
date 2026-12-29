"""Drive action styles and check transient editor ink without OS input."""
import argparse
import time
from document import configure, wait_for, workspace
from window_alignment import pixels

SOURCE = "\n"*8 + "A sample paragraph  "
PROFILE = {"interface_theme": "Light", "ltex": {"enabled": False}, "floating_status_history": False, "auto_save": False}
PREFIX = "settings.editor.effects."
STYLES = ("Explosion", "Shotgun", "Flamethrower", "Railgun", "Plasma")


def panel(s):
    s.key("cmd+,")
    s.button("Effects")
    assert PREFIX+"enabled" in s.controls()


def choose(s, name, value):
    s.button(PREFIX+name)
    if name.endswith(".particles"):
        choices = s.controls()
        assert all("menu.item."+style in choices for style in (*STYLES, "Twinkle", "Gather", "Orbit", "Confetti", "Off"))
    s.button("menu.item."+value)


def quiet(s):
    wait_for("last effect retires", lambda: not s.post("effects")["live"], 4)
    end = s.post("effects")
    assert end["active_count"] == 0 and not end["feedback"]
    time.sleep(.09)
    assert s.post("effects")["counts"] == end["counts"]


def painted(opts, s, label):
    # Capture the same source and caret twice. Require changed pixels
    # across multiple columns to exclude a blinking caret on an idle frame.
    live = s.post("snapshot")
    source = s.controls()["source"]
    quiet(s)
    end = s.post("snapshot")
    a, w, _, scale = pixels(opts.binary, live)
    b = pixels(opts.binary, end)[0]
    x0 = int((source["x"]-source["width"]/2)*scale) + 120
    y0 = int((source["y"]-source["height"]/2)*scale)
    xs = set()
    for y in range(y0+100, y0+470):
        for x in range(x0, x0+630):
            i = (y*w+x)*4
            if abs(a[i]-b[i]) + abs(a[i+1]-b[i+1]) + abs(a[i+2]-b[i+2]) > 32:
                xs.add(x)
    assert len(xs) > 12, (label, len(xs), live["path"], end["path"])
    print("Capture", label, live["path"], len(xs), "changed source columns", flush=True)


def defaults(opts):
    theme = "forest-dark" if opts.interactive else "ocean-light"
    with workspace("Defaults.typ", SOURCE, opts, profile=PROFILE, extra=("--ui-theme", theme)) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        initial = s.post("effects")
        settings = initial["options"]
        assert settings["enabled"] and not settings["same_for_all"] and not settings["cursor_afterburner"]
        styles = {"typing": "Twinkle", "newline": "Confetti", "indent": "Twinkle", "delete": "Gather",
                  "comment": "Confetti", "undo": "Orbit", "redo": "Orbit", "cut": "Gather",
                  "copy": "Twinkle", "paste": "Confetti"}
        assert {k: v["particles"] for k, v in settings["actions"].items()} == styles
        assert all(not any(v[key] for key in ("shake", "flash", "glow", "lingering"))
                   for v in settings["actions"].values())
        s.select(len(SOURCE))
        s.key("delete")
        s.key("cmd+z")
        assert s.post("effects") == initial
        panel(s)
        for key in styles:
            s.button("settings.effects.try."+key)
            demo = s.post("effects")
            assert demo["counts"]["last_action"].lower() == key
            assert set(demo["live_styles"]) == {styles[key]}, (key, demo)
        if opts.capture:
            s.snapshot("per-action preview")
        s.key("cmd+w")
        assert s.post("effects") == initial and s.source() == SOURCE
        for action, cmd, value in (("Typing", "text", "x"), ("Delete", "key", "backspace"),
                                   ("Undo", "key", "cmd+z"), ("Redo", "key", "cmd+shift+z"),
                                   ("Paste", "paste", "ink")):
            s.post(cmd, value)
            fx = s.post("effects")
            style = styles[action.lower()]
            assert fx["counts"]["last_action"] == action and set(fx["live_styles"]) == {style}
            assert 1 < fx["active_count"] <= 20 and not fx["feedback"]
            if opts.capture:
                time.sleep(.08)
                painted(opts, s, theme+" "+action)
            else:
                quiet(s)
        s.select(8)
        s.key("delete")
        assert s.post("effects")["counts"]["last_action"] == "Delete"
        panel(s)
        s.button(PREFIX+"enabled")
        s.key("cmd+w")
        assert not s.post("effects")["options"]["enabled"]
        s.post("text", "quiet")
        s.key("cmd+z")
        assert not s.post("effects")["live"] and not s.post("cues")["scheduled"]
        panel(s)
        assert not s.post("effects")["options"]["enabled"]
        s.button("settings.effects.try.undo")
        assert s.post("effects")["live_styles"] == {"Orbit": 16}
        s.key("cmd+w")
        assert not s.post("effects")["live"]
        s.restore()
        print("PASS enabled defaults, all ten row previews, both deletes, directional history, toggle and retirement", flush=True)


def actions(opts):
    # An explicit off switch, including a saved action with the original
    # missing-particle fallback, must survive the new defaults.
    profile = {**PROFILE, "editor_effects": {"enabled": False, "actions": {"typing": {}}}}
    with workspace("Actions.typ", SOURCE, opts, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        orig = s.post("effects")
        defaults = orig["options"]
        assert not defaults["enabled"] and defaults["density"] == "Medium"
        assert len(defaults["actions"]) == 10
        assert defaults["actions"]["typing"]["particles"] == "Explosion"
        s.select(len(SOURCE))
        s.key("cmd+z")
        s.key("cmd+shift+z")
        panel(s)
        s.button("settings.effects.preview")
        demo = s.post("effects")
        assert demo["live_styles"] == {"Explosion": 48} and demo["options"] == defaults
        s.key("cmd+w")
        assert s.post("effects") == orig and s.source() == SOURCE
        panel(s)
        s.button(PREFIX+"enabled")
        s.button(PREFIX+"density")
        s.key("up")
        s.key("enter")
        s.button(PREFIX+"cursor_trail")
        s.key("escape")
        assert s.post("effects")["options"]["density"] == "Low"
        if opts.capture:
            s.snapshot("action options")
        s.key("cmd+w")
        s.select(len(SOURCE))
        for i, style in enumerate(STYLES):
            if i:
                panel(s)
                choose(s, "typing.particles", style)
                s.key("cmd+w")
            s.post("text", "x")
            result = s.post("effects")
            assert result["live_styles"] == {style: 24}, result
            assert result["counts"]["burst_count"] == i+1
            wait_for("animation paints after the input", lambda: s.post("effects")["counts"]["marks"] > 0, 2)
            if opts.capture:
                time.sleep(.09)
                painted(opts, s, style)
            else:
                quiet(s)
        panel(s)
        assignment = {"newline": "Shotgun", "indent": "Plasma", "delete": "Explosion", "comment": "Railgun",
                      "undo": "Flamethrower", "redo": "Explosion", "copy": "Plasma", "cut": "Railgun", "paste": "Shotgun"}
        for key, style in assignment.items():
            choose(s, key+".particles", style)
        children = s.post("effects")["options"]["actions"]
        assert all(children[k]["particles"] == v for k, v in assignment.items())
        s.button(PREFIX+"same_for_all")
        assert PREFIX+"copy.particles" not in s.controls()
        s.button(PREFIX+"same_for_all")
        assert s.post("effects")["options"]["actions"] == children
        s.key("cmd+w")
        s.key("cmd+,")
        s.button("Appearance")
        s.button("Dark")
        s.key("cmd+w")
        assert s.post("frame")["frame"]["backdrop"]["dark"]
        expected = len(STYLES)
        for key, action in (("enter", "Newline"), ("tab", "Indent"), ("backspace", "Delete"),
                            ("cmd+/", "Comment"), ("cmd+/", "Comment"), ("cmd+z", "Undo"),
                            ("cmd+shift+z", "Redo"), ("cmd+c", "Copy"), ("cmd+x", "Cut"),
                            ("cmd+v", "Paste"), ("context.edit.copy", "Copy"),
                            ("context.edit.toggle_comment", "Comment")):
            if key == "cmd+c":
                text = s.source()
                s.key("cmd+a")
            if key.startswith("context."):
                s.select(8, 4)
                s.post("context")
                s.button(key)
            else:
                s.key(key)
            expected += 1
            result = s.post("effects")
            c = result["counts"]
            assert (c["burst_count"], c["last_action"], c["last_style"]) == (
                expected, action, assignment[action.lower()]), (key, result)
            assert 0 < result["active_count"] <= 256 and c["peak"] <= 256
            if key in ("cmd+c", "cmd+x"):
                assert s.post("clipboard")["clipboard"] == text
            if key == "cmd+v":
                assert s.source() == text
            if key == "context.edit.copy":
                assert s.post("clipboard")["clipboard"] == "A sa"
        quiet(s)
        s.post("context")
        s.key("escape")
        s.key("right")
        assert not s.post("effects")["live"]
        s.restore()
        print("PASS five particle styles, ten actions, private clipboard, preview isolation and retirement", flush=True)


def feedback(opts):
    actions = {key: {"particles": None, flag: True} for key, flag in
               (("typing", "shake"), ("indent", "flash"), ("newline", "glow"))}
    profile = {**PROFILE, "interface_theme": "Dark", "editor_effects": {"enabled": True, "actions": actions}}
    with workspace("Feedback.typ", SOURCE, opts, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(len(SOURCE))
        for key in ("cmd+z", "cmd+shift+z", "escape"):
            s.key(key)
        assert s.post("effects")["counts"]["burst_count"] == 0
        for i, (key, action) in enumerate((("text", "Typing"), ("tab", "Indent"), ("enter", "Newline")), 1):
            if key == "text":
                s.post("text", "x")
            else:
                s.key(key)
            event = s.post("effects")
            c = event["counts"]
            assert event["live"] and event["feedback"] and not event["live_styles"]
            assert c["feedback_count"] == i and c["last_feedback"] == action
            assert not c["emitted_count"] and not c["burst_count"]
            if opts.capture:
                time.sleep(.035)
                painted(opts, s, action)
            else:
                quiet(s)
        panel(s)
        s.button(PREFIX+"typing.shake")
        s.key("cmd+w")
        s.post("text", "t")
        assert not s.post("effects")["live"]
        panel(s)
        s.button(PREFIX+"typing.glow")
        choose(s, "typing.particles", "Explosion")
        choose(s, "typing.lingering", "Embers")
        s.button(PREFIX+"enabled")
        s.key("cmd+w")
        s.post("text", "x")
        assert not s.post("effects")["live"]
        panel(s)
        s.button(PREFIX+"enabled")
        s.key("cmd+w")
        s.post("text", "z")
        assert s.post("effects")["live_styles"] == {"Explosion": 48, "Embers": 12}
        time.sleep(.74)
        assert s.post("effects")["live_styles"] == {"Embers": 12}
        quiet(s)
        panel(s)
        choose(s, "typing.lingering", "Smoke")
        choose(s, "density", "High")
        s.button(PREFIX+"scale_with_edit")
        s.key("cmd+w")
        s.post("text", "abcd")
        assert s.post("effects")["live_styles"] == {"Explosion": 120, "Smoke": 20}
        for _ in range(12):
            s.post("text", "b")
        assert s.post("effects")["counts"]["peak"] == 256
        s.post("window", "deactivate")
        assert not s.post("effects")["live"]
        s.post("window", "activate")
        assert not s.post("effects")["live"]
        s.restore()
        print("PASS independent Shake, Flash, Glow, master off, tails, bounded rapid input and focus loss", flush=True)


def trails(opts):
    profile = {**PROFILE, "editor_effects": {"enabled": True, "cursor_afterburner": True}}
    with workspace("Trails.typ", SOURCE, opts, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(len(SOURCE))
        for i, style in enumerate(("Jet", "Stardust", "Ribbon", "Ripple")):
            if i:
                panel(s)
                choose(s, "cursor_trail", style)
                s.key("cmd+w")
            before = s.post("effects")["counts"]
            s.key("left")
            r = s.post("effects")
            assert 0 < r["live_styles"].get(style, 0) <= 24, r
            assert r["counts"]["cursor_bursts"] == before["cursor_bursts"] + 1
            assert r["counts"]["burst_count"] == 0
            quiet(s)
        s.post("text", "e")
        assert s.post("effects")["live"]
        s.key("cmd+n")
        assert not s.post("effects")["live"] and s.source() == ""
        s.key("cmd+w")
        assert not s.post("effects")["live"]
        s.restore()
        print("PASS four keyboard cursor trails and tab replacement", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    defaults(opts)
    actions(opts)
    feedback(opts)
    trails(opts)
