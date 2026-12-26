"""Check alpha and saved appearance controls against offscreen Metal viewports."""
import argparse
import json
import subprocess
from document import configure, workspace, ROOT, EVIDENCE, wait_for


def check(opts):
    tool = EVIDENCE / "alpha"
    subprocess.run(["xcrun", "clang", "-fobjc-arc", "-framework", "Foundation", "-framework", "ImageIO",
                    "-framework", "CoreGraphics", ROOT / "blood/tests/alpha.m", "-o", tool], check=True, timeout=30)
    reference = ROOT / "docs/ui-snapshots/latest/main--catppuccin-latte.png"
    src = (ROOT / "docs/ui-snapshots/theme-fixture.typ").read_text()
    prefs = {"interface_theme": "Light", "light_theme": {"source": "builtin", "value": "catppuccin-latte"}}
    captures = []
    for changed in (False, True):
        if changed:
            prefs.update({"theme_invert": True, "theme_hue_shift_degrees": -75,
                          "theme_colors": {"contrast": 110, "luminosity": 10, "brightness": -3, "saturation": 80},
                          "rainbow_brackets": {"enabled": False},
                          "indentation_guides": False,
                          "typst_overrides": {"styles": {"heading": {"weight": 700, "italic": True}, "function": {"underline": True}}},
                          "highlight_rules": [{"text": "the", "enabled": True, "style": {"underline": True, "weight": 700}}]})
        with workspace("appearance.typ", src, opts, profile=prefs) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            editor = s.post("editor")
            assert editor["rainbow"] == editor["guides"] == (not changed)
            captures.append(s.post("snapshot")["path"])
            print("Capture", "adjusted" if changed else "default", captures[-1], flush=True)
            if not changed:
                continue
            s.key("cmd+,")
            s.post("text", "theme_hue_shift_degrees")
            s.key("enter")
            s.key("cmd+a")
            s.post("text", "-120")
            s.key("enter")
            prefs_file = s.path.parent / "prefs/app.ron"
            def saved():
                settings = json.loads(json.loads(prefs_file.read_text())["tiptoptyp.settings.v1"])
                return settings.get("theme_hue_shift_degrees") == -120 and settings.get("theme_colors") == prefs["theme_colors"]
            wait_for("negative hue and all saved tone channels", saved)
            s.key("cmd+w")
            assert s.path.read_text() == s.source() == src
    subprocess.run([tool, reference, *captures], check=True, timeout=10)
    print("PASS shared theme inversion, hue, opacity, signed slider and editor preferences", flush=True)


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
