"""Compare named viewport captures with the surfaces reached by driving the actual app."""
import argparse
from pathlib import Path
import subprocess

from document import configure, workspace, wait_for
from window_alignment import pixels, frame_check
from menus import menu


def scene_profile(profile=None):
    # Named screenshots render a visible insertion point. Match that phase
    # in the disposable driven window, even across long comparisons.
    return {**(profile or {}), "blink_caret": False}


def scene_workspace(path, content, opts, files=None, profile=None, extra=()):
    return workspace(path, content, opts, files, scene_profile(profile), extra)


def region(image, bounds):
    data, w, h, scale = image
    x, y, width, height = bounds
    left, right = round(x * scale), round((x + width) * scale)
    top, bottom = round(y * scale), round((y + height) * scale)
    assert 0 <= left < right <= w and 0 <= top < bottom <= h
    return b"".join(data[(j*w+left)*4:(j*w+right)*4] for j in range(top, bottom))


def control_bounds(s, *names):
    controls = s.controls()
    items = [controls[k] for k in names]
    left = min(c["x"]-c["width"]/2 for c in items)
    top = min(c["y"]-c["height"]/2 for c in items)
    right = max(c["x"]+c["width"]/2 for c in items)
    bottom = max(c["y"]+c["height"]/2 for c in items)
    return left, top, right-left, bottom-top


def standalone(opts, theme, scene, *paths):
    engine = "--partial" if opts.interactive else "--pdfium"
    run = subprocess.run([opts.binary, engine, "--ui-theme", theme, "--ui-snapshot-scene", scene,
                          "--ui-screenshot-exit", *paths], text=True, capture_output=True, timeout=25)
    assert run.returncode == 0, (scene, run.returncode, run.stderr[-400:])
    path = Path(run.stdout.strip())
    assert path.is_file() and path.suffix == ".png", (scene, run.stdout)
    return str(path)


def settings(opts):
    frames = []
    theme = "forest-dark" if not opts.interactive else "ocean-light"
    with scene_workspace("Scene.typ", "= Sample\n", opts, extra=("--ui-theme", theme)) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.key("cmd+,")
        wait_for("Settings", lambda: s.focused("Settings"))
        for scene, key in (("settings-window", None), ("settings-theme-picker", "Light theme"),
                           ("settings-dark-theme-picker", "Dark theme"), ("typst-overrides-window", "Typst syntax")):
            if key:
                s.button(key)
            syntax = key == "Typst syntax"
            if syntax:
                assert s.post("syntax")["syntax"]["role"] == "plain"
            elif key:
                menu(s, key)
            driven = s.post("snapshot")
            raw = dict(driven, label=scene, path=standalone(opts, theme, scene))
            assert raw["path"] != driven["path"]
            assert pixels(opts.binary, raw) == pixels(opts.binary, driven), (scene, raw["path"], driven["path"])
            frames.append((raw, s.post("controls")["controls"], "syntax" if syntax else "settings"))
            if key:
                s.key("escape")
        s.key("cmd+w")
        s.key("cmd+shift+p")
        s.post("text", "code_font_family")
        assert menu(s, "Commands")["selected"] == "settings.code_font_family"
        s.key("return")
        assert menu(s, "Editor font family")["selected"] == ":default"
        scene = "settings-font-picker"
        driven = s.post("snapshot")
        raw = dict(driven, label=scene, path=standalone(opts, theme, scene))
        assert pixels(opts.binary, raw) == pixels(opts.binary, driven)
        frames.append((raw, s.post("controls")["controls"], "settings"))
        s.key("escape")
        s.key("cmd+w")
        assert s.source() == "= Sample\n"
    frame_check(opts, frames, "settings-scenes")
    print("PASS five named Settings scenes match independent CLI interactions, including alpha", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    settings(options)
