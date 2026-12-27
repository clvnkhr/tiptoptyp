"""Live appearance changes, window overrides and independent blur/tint state."""
import argparse
import json
from document import workspace, configure, wait_for
from window_alignment import PROFILE, SOURCE, frame_check, slider


def observe(opts):
    prefs = {**PROFILE, "interface_theme": "System", "workspace_themes": {"/other": PROFILE["dark_theme"]}}
    with workspace("System.typ", SOURCE, opts, profile=prefs) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        selection = s.selection()
        path = s.path.parent / "prefs/app.ron"

        def mode(which):
            s.post("appearance", which)
            f = s.post("frame")["frame"]
            assert f["materials"] == 1
            return f["palette"]

        assert mode("light") == "ocean-light"
        s.trigger("preview.popout")
        for v in ("dark", "light", "light", "dark"):
            palette = mode(v)
            assert palette == ("forest-dark" if v == "dark" else "ocean-light")
            child = s.post("preview-window", "frame")["frame"]
            assert child["palette"] == palette and child["materials"] == 1
        s.post("preview-window", "close")
        s.key("cmd+,")
        assert mode("light") == "ocean-light" and mode("dark") == "forest-dark"
        s.button("Light")
        assert mode("dark") == "ocean-light"
        s.button("Follow system")
        assert mode("dark") == "forest-dark"
        s.key("cmd+w")
        s.trigger("window.theme")
        s.post("text", "catppuccin-latte")
        s.key("enter")
        wait_for("selected window-only theme", lambda: s.post("frame")["frame"]["palette"] == "catppuccin-latte")
        assert mode("dark") == "catppuccin-latte" and mode("light") == "catppuccin-latte"
        s.key("cmd+,")
        s.button("Dark")
        assert mode("light") == "forest-dark"
        s.key("cmd+w")
        saved = json.loads(json.loads(path.read_text())["tiptoptyp.settings.v1"])
        assert saved["interface_theme"] == "Dark" and saved["workspace_themes"] == prefs["workspace_themes"]
        assert s.selection() == selection and s.path.read_text() == s.source() == SOURCE
        s.post("appearance", "system")
        assert s.post("frame")["frame"]["palette"] == "forest-dark"
    print("PASS live system changes, duplicate events, Settings, detached preview, explicit modes and independent window overrides", flush=True)


def independent(opts):
    frames = []
    with workspace("Fades.typ", SOURCE, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")

        def capture(label, heading=""):
            event = s.post("snapshot")
            frames.append((dict(event, label=label), s.post("controls")["controls"], heading))
            return event["frame"]

        s.key("cmd+,")
        s.button("Effect fades toward")
        s.button("Down")
        s.button("Transparency fades toward")
        s.button("Left")
        settings = capture("independent-settings", "settings")
        b = settings["backdrop"]
        assert settings["materials"] == 2 and b["effect_vertical"] and not b["vertical"]
        assert b["effect_from"] > 0 and b["effect_to"] == 0 and b["start"] == 1 and b["end"] == .8
        s.key("cmd+w")
        main = capture("independent-editor")
        assert main["backdrop"] == b and main["materials"] == 2
        s.trigger("window.toggle_fullscreen")
        full = capture("fullscreen")
        assert full["materials"] == 3 and not full["transparent"] and full["backdrop"]["glass"] == 0
        s.key("cmd+,")
        # Other stages keep the saved material while the main editor is solid.
        assert s.post("frame")["frame"]["backdrop"] == b
        s.button("Transparency fades toward")
        s.button("Right")
        slider(s, 62)
        updated = s.post("frame")["frame"]
        assert updated["materials"] == 1 and updated["backdrop"]["start"] == .62
        s.key("cmd+w")
        assert s.post("frame")["frame"]["materials"] == 3
        s.trigger("window.toggle_fullscreen")
        returned = capture("restored-fade")
        assert returned["materials"] == 4 and returned["backdrop"] == updated["backdrop"]
        s.key("cmd+,")
        s.button("Transparency fades toward")
        s.button("Uniform")
        s.button("Effect fades toward")
        s.button("Uniform")
        s.key("cmd+w")
        restored = capture("restored-uniform")
        assert restored["materials"] == 5 and restored["backdrop"]["effect_from"] == restored["backdrop"]["effect_to"]
        assert s.source() == SOURCE
    frame_check(opts, frames, "window-themes")
    print("PASS independent axes, no tint-driven glass churn, separate windows and full-screen recovery", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    observe(options)
    independent(options)
