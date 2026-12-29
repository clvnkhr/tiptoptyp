"""Look up settings, move the private pointer and compare independent captures."""
import argparse
import time

from document import configure, workspace, wait_for
from scenes import standalone
from window_alignment import pixels


def control(s, name, kind="settings.item"):
    return next(h for h in s.post("controls")["controls"] if h["name"] == kind and h["hint"] == name)


def hover(s, name):
    h = control(s, name)
    return s.post("hover", h["x"] - h["width"] * .25, h["y"])


def inspect(s, name):
    result = s.post("tooltip")
    return result if result["card"] and result["card"]["name"] == name else None


def exercise(opts):
    # A setting jump highlights the target for 1.8 s. Capture the hover in
    # that same interaction before starting any independent app processes.
    frames = {}
    theme = "forest-dark" if opts.interactive else "ocean-light"
    with workspace("Hint.typ", "= Settings\n", opts, extra=("--ui-theme", theme)) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("setting", "theme_colors")
        wait_for("Color adjustments", lambda: s.focused("Settings"))
        for name in ("Luminosity", "Brightness", "Saturation", "Contrast"):
            h = control(s, name)
            assert 40 <= h["y"] - h["height"]/2 and h["y"] + h["height"]/2 <= 560
        frames["settings-colors"] = s.post("snapshot")
        original = s.post("controls")
        assert hover(s, "Luminosity")["pending"]
        wait_for("explanation", lambda: inspect(s, "theme_colors.luminosity"))
        tip = inspect(s, "theme_colors.luminosity")
        assert "midtones" in tip["card"]["text"]
        assert s.post("controls") == original
        frames["settings-tooltip"] = s.post("snapshot")
        assert hover(s, "Contrast")["pending"]
        assert hover(s, "Saturation")["pending"]
        wait_for("replacement", lambda: inspect(s, "theme_colors.saturation"))
        s.post("wheel", 0, -100, 330, 351)
        after = s.post("tooltip")
        assert not after["pending"] and after["card"] is None, after
        s.post("setting", "theme_colors")
        hover(s, "Brightness")
        s.post("window", "deactivate")
        s.post("window", "activate", "settings")
        time.sleep(.4)
        assert not s.post("tooltip")["card"]
        hover(s, "Luminosity")
        s.key("cmd+w")
        s.post("setting", "auto_pair_delimiters")
        wait_for("Reopened on Editor", lambda: s.focused("Settings"))
        time.sleep(.4)
        assert not s.post("tooltip")["card"]
        frames["bracket-settings"] = s.post("snapshot")
        s.post("resize", 370, 290)
        s.post("setting", "auto_pair_delimiters")
        assert hover(s, "Pair delimiters")["pending"]
        wait_for("compact explanation", lambda: inspect(s, "auto_pair_delimiters"))
        x, y, width, height = s.post("tooltip")["box"]
        assert 0 <= x < x+width <= 370 and 0 <= y < y+height <= 290
        if opts.capture:
            s.snapshot("compact-help")
        s.key("tab")
        assert not s.post("tooltip")["card"]
        s.key("cmd+w")
        assert s.source() == "= Settings\n"
    for scene, actual in frames.items():
        if opts.capture:
            print("Capture", scene, actual["path"], flush=True)
        expected = dict(actual, path=standalone(opts, theme, scene))
        assert actual["path"] != expected["path"]
        assert pixels(opts.binary, actual) == pixels(opts.binary, expected), (scene, actual["path"], expected["path"])
    print("PASS Settings destinations, independent pixels, hover handoff, focus, cancellation and compact bounds")


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
