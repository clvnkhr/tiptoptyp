"""Physical right-button routing and rejection of stale native input."""
import argparse
import subprocess
from document import ROOT, configure, workspace, wait_for
from settings_search import prefs
from text_keys import shortcuts
from menus import menu, closed


def click(s, target, at, *flags):
    s.post("window", "click", target, at["x"], at["y"], *flags)


def control(s, hint):
    return next(c for c in s.post("controls")["controls"] if c["hint"] == hint)


def interaction(opts):
    source = "= Hidden input\n\nWords in this document.\n"
    profile = {"auto_save": False, "interface_theme": "Light"}
    with workspace("Input.typ", source, opts, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        editor = s.controls()["source"]
        for flags in ("right", "ctrl"):
            click(s, "editor", editor, flags)
            menu(s, "Editor actions")
            if flags == "right" and opts.capture:
                s.snapshot("secondary button")
            s.post("window", "key", "editor", "escape")
            closed(s)
        print("PASS secondary click and Control-click through the Blood UI event inbox", flush=True)

        s.key("cmd+comma")
        wait_for("Settings", lambda: s.focused("Settings"))
        before = s.post("state")
        for iteration in range(3):
            mode = "Dark" if iteration % 2 == 0 else "Light"
            target = control(s, mode)
            click(s, "settings", target, "right")
            assert prefs(s)["interface_theme"] != mode
            number = control(s, "Interface scale (%)")
            click(s, "settings", dict(number, x=number["x"] - number["width"]/2 + 8))
            wait_for("number editor", lambda: s.post("settings")["focus"] == "settings.value.ui_scale_percent")
            assert s.focused("Settings") and not s.post("state")["modal"]
            if opts.capture and iteration == 0:
                s.snapshot("numeric draft")
            s.post("text", "900")
            s.key("enter")
            assert s.post("settings")["issue"] and s.focused("Settings")
            s.key("escape")
            assert not s.post("settings")["issue"] and prefs(s).get("ui_scale_percent", 100) == 100
            # A real confirmation must still discard all peer input across dismissal.
            s.key("cmd+f")
            s.post("text", "settings.reset")
            s.key("enter")
            wait_for("reset confirmation", lambda: s.focused("Reset shared settings"))
            assert s.post("state")["modal"]
            for _ in range(3):
                click(s, "settings", target)
                click(s, "editor", editor, "right")
                s.post("window", "key", "editor", "cmd+n")
            assert s.focused("Reset shared settings")
            s.key("escape")
            wait_for("settings after dismissing confirmation", lambda: s.focused("Settings"))
            s.post("setting", "appearance")
            wait_for("Appearance", lambda: s.post("settings")["group"] == "Appearance")
            target = control(s, mode)
            now = s.post("state")
            assert now["owner"] == before["owner"] and len(now["chrome"]["tabs"]) == 1
            assert s.source() == source and prefs(s)["interface_theme"] != mode
            click(s, "settings", target)
            wait_for("new click after dismissal", lambda: prefs(s)["interface_theme"] == mode)
            assert s.focused("Settings")
        s.key("cmd+w")
        wait_for("editor", lambda: s.focused(s.path.name))
        closed(s)
        assert len(s.post("state")["chrome"]["tabs"]) == 1
        s.post("window", "key", "editor", "cmd+n")
        wait_for("new tab from fresh key", lambda: len(s.post("state")["chrome"]["tabs"]) == 2)
        s.key("cmd+w")
        assert s.source() == source
        print("PASS three inline number drafts with range validation and three real confirmation cycles, discarded Settings clicks, right clicks and new-tab keys, fresh actions and unchanged source", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    subprocess.run([ROOT / "blood/out/window-input"], check=True, timeout=12)
    interaction(options)
    shortcuts(options)
