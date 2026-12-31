"""Capture requests use only Blood UI's own viewport and private input."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile

from document import configure, workspace, wait_for, ROOT, EVIDENCE
from settings_search import prefs


def image(path):
    data = path.read_bytes()
    assert data.startswith(b"\x89PNG\r\n\x1a\n") and len(data) > 1024, path
    assert path.stat().st_mode & 0o077 == 0 and not path.is_symlink(), path
    return struct.unpack(">II", data[16:24]), hashlib.sha256(data).digest()


def run(opts, base, *arguments, code=0, env=None):
    renderer = "--partial" if opts.interactive else "--pdfium"
    clean = {k: v for k, v in os.environ.items() if not k.startswith("TIPTOPTYP_UI_")}
    extra = {"TIPTOPTYP_UI_" + k: v for k, v in (env or {}).items()}
    p = subprocess.run([opts.binary, renderer, *arguments, "--ui-screenshot-exit"],
                       text=True, capture_output=True, cwd=base, timeout=60,
                       env={**clean, **extra, "TIPTOPTYP_UI_TRACE": "1"})
    assert p.returncode == code, (p.returncode, arguments, p.stdout[-200:], p.stderr[-350:])
    if code:
        assert not p.stdout and p.stderr.strip(), p.stdout
        return []
    paths = [Path(name) for name in p.stdout.splitlines()]
    assert paths and all(file.is_relative_to(base / ".tiptoptyp") for file in paths), paths
    for path in paths:
        image(path)
    return paths


def concurrent_publication(base, first, second):
    probe = base / "capture-conflict"
    source = Path(__file__).resolve().with_name("capture_conflict.m")
    subprocess.run(["xcrun", "clang", "-fobjc-arc", "-Wall", "-Werror", "-O2", "-Wl,-dead_strip",
                    source, "-framework", "Foundation", "-framework", "CoreGraphics", "-liconv", "-o", probe],
                   check=True, timeout=30)
    result = subprocess.check_output([probe, first, second], text=True, cwd=base, timeout=10)
    path = Path(result.strip())
    assert path.parent == base / ".tiptoptyp/screenshots/blood" and image(path) == image(second)
    print("PASS two simultaneous numbered captures preserve both images", flush=True)


def queue(opts, base):
    args = ["--ui-screenshot-step", "ocean-light, settings-window, off, 0",
            "--ui-screenshot-step=forest-dark, main, 0, 0",
            "--ui-screenshot-step", "ocean-light,settings-window,yes,-45",
            "--ui-screenshot-step", "ocean-light,settings-window,false,0",
            "--ui-screenshot-step", "forest-dark,preview-window,0,+12",
            "--ui-screenshot-latest", "--ui-screenshot-settle", "1"]
    a, b, c, d, e = run(opts, base, *args)
    latest = base / ".tiptoptyp/screenshots/blood/latest"
    assert [a, b, c, d, e] == [latest / name for name in (
        "settings-settings-window--ocean-light.png", "main--forest-dark.png",
        "settings-settings-window--ocean-light-inverted-hue-m45.png",
        "settings-settings-window--ocean-light.png", "preview-window--forest-dark-hue-p12.png")]
    assert image(a)[0] == image(c)[0] == (1460, 1120) and image(a)[1] != image(c)[1]
    assert image(b)[0] == (3024, 1774) and image(e)[0] == (1440, 1710)
    single, = run(opts, base, "--ui-theme=ocean-light", "--ui-theme-invert", "--ui-theme-hue-shift=-45",
                  "--ui-snapshot-scene=settings-window", "--ui-screenshot-settle=0")
    assert image(single) == image(c)
    concurrent_publication(base, a, b)
    print("PASS ordered batch, fresh themes, exact transformed pixels, repeated latest name and detached preview", flush=True)
    one, two = run(opts, base, "--no-ui-screenshots", "--ui-screenshots", "--ui-screenshot", "main:My view",
                   "--ui-screenshot=Settings:Notes / A", "--ui-screenshot-subdir", "screenshots/a b/QA",
                   "--ui-screenshot-settle=3", "--ui-screenshot-shortcut", "cmdorctrl+shift+F11",
                   "--no-ui-screenshot-exit")
    for n, (path, label, size) in enumerate([(one, "main-my-view", (3024, 1774)),
                                            (two, "settings-notes-a", (1460, 1120))], start=1):
        assert path.parent == base / ".tiptoptyp/screenshots/a b/QA"
        assert re.fullmatch(rf"\d{{13}}-{n:04}-{label}\.png", path.name), path
        assert image(path)[0] == size
    settings, = run(opts, base, "--no-ui-theme-invert", "--ui-theme-hue-shift", "0", env={
        "SCREENSHOT_LATEST": "on", "SCREENSHOTS_ENABLED": "no", "SCREENSHOTS": "settings:custom",
        "THEME": "ocean-light", "THEME_INVERT": "on", "THEME_HUE_SHIFT": "123", "SCREENSHOT_SETTLE_FRAMES": "0",
        "SNAPSHOT_SCENE": "settings-window", "SCREENSHOT_SHORTCUT": "off", "SCREENSHOT_EXIT": "false"})
    assert settings == latest / "settings-custom-settings-window--ocean-light.png"
    assert image(settings) == image(a)
    print("PASS target order, safe labels, dimensions, nested output, environment and command line precedence", flush=True)


def safety(opts, base):
    for flags in [("--ui-theme=",), ("--ui-screenshot", ":label"), ("--ui-screenshot", "main:"),
                  ("--ui-screenshot-latest",), ("--ui-theme-hue-shift", "-181"),
                  ("--ui-screenshot-subdir=/tmp",), ("--ui-screenshot-subdir", "screenshots/../private"),
                  ("--ui-screenshot-settle", "256"), ("--ui-screenshot-shortcut", "cmd+a+b"),
                  ("--ui-snapshot-scene", "main", "--no-ui-screenshots"),
                  ("--ui-screenshot", "made-up:wrong"), ("--ui-screenshot", "settings", "--ui-snapshot-scene=main"),
                  ("--ui-screenshot-step=forest-dark,main,true,0", "--ui-theme", "forest-dark"),
                  ("--ui-screenshot-step=ocean-light,main,0,0", "--ui-screenshot-step=x,main,1,0")]:
        run(opts, base, *flags, code=2)
    run(opts, base, code=2, env={"THEME_INVERT": "bad"})
    assert not list(base.rglob("*.png"))
    folder = base / ".tiptoptyp"
    folder.mkdir(exist_ok=True)
    outside = base / "outside"
    outside.mkdir()
    (folder / "redirect").symlink_to(outside, target_is_directory=True)
    run(opts, base, "--ui-screenshot-subdir=redirect/nested", "--ui-snapshot-scene=settings-window", code=1)
    assert not list(outside.iterdir())
    stable = folder / "screenshots/blood/latest"
    stable.mkdir(parents=True)
    path = stable / "settings-settings-window--ocean-light.png"
    args = ["--ui-screenshot-latest", "--ui-theme=ocean-light", "--ui-snapshot-scene=settings-window"]
    path.write_text("untouched")
    run(opts, base, *args, code=1)
    assert path.read_text() == "untouched"
    path.rename(outside / "existing")
    path.symlink_to(outside / "existing")
    run(opts, base, *args, code=1)
    assert path.is_symlink() and path.read_text() == "untouched" and list(stable.iterdir()) == [path]
    print("PASS preflight, protected paths, symlinks, existing non-images and failed-write cleanup", flush=True)


def manual(opts):
    folder = ROOT / ".tiptoptyp/screenshots/blood"
    folder.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        here = Path(temp)
        output = "--ui-screenshot-subdir=" + str(here.relative_to(ROOT / ".tiptoptyp"))
        for option in ["--no-ui-screenshots", "--ui-screenshot-shortcut=none", "--ui-screenshot-shortcut=cmd+shift+f11"]:
            with workspace("Options.typ", "= Capture test\n", opts, extra=(output, option)) as s:
                s.renderer("Tinymist" if opts.interactive else "PDFium")
                before = set(here.iterdir())
                s.key("cmd+shift+F12")
                assert set(here.iterdir()) == before
                if option == "--no-ui-screenshots":
                    try:
                        s.post("snapshot")
                    except RuntimeError as err:
                        assert "capture failed" in str(err).lower(), err
                    else:
                        raise AssertionError("Disabled capture succeeded")
                elif option.endswith("none"):
                    assert Path(s.post("snapshot")["path"]).parent == here
                else:
                    for which, expected in [("main", (3024, 1774)), ("settings", (1460, 1120))]:
                        if which == "settings":
                            s.key("cmd+,")
                            wait_for("settings focus", lambda: s.focused("Settings"))
                        old = set(here.iterdir())
                        s.key("cmd+shift+F11")
                        wait_for(which + " capture", lambda: len(set(here.glob(f"*-{which}.png")) - old) == 1)
                        path, = set(here.iterdir()) - old
                        assert path.name.endswith("-" + which + ".png") and image(path)[0] == expected, path
                    s.key("cmd+w")
                assert s.source() == "= Capture test\n"
    print("PASS disabled capture, shortcut off, custom keys in editor and Settings, private output", flush=True)
    profile = {"interface_theme": "Dark", "theme_hue_shift_degrees": 14}
    with workspace("Launch.typ", "= Profile\n", opts, profile=profile,
                   extra=("--ui-theme", "ocean-light", "--ui-theme-invert", "--ui-theme-hue-shift=-15")) as s:
        assert s.post("frame")["frame"]["palette"] == "ocean-light"
        s.key("cmd+,")
        s.button("Translucent background")
        s.key("cmd+w")
        data = prefs(s)
        assert not data["window_background"]["enabled"]
        assert data["interface_theme"] == "Dark" and data["theme_hue_shift_degrees"] == 14
        assert "theme_invert" not in data and "light_theme" not in data
    print("PASS updating a preference preserves the original saved theme, hue and inversion", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    for check in [safety, queue]:
        with tempfile.TemporaryDirectory(dir=EVIDENCE) as folder:
            check(opts, Path(folder).resolve())
    manual(opts)
