"""Nonmodal command settings, concurrent windows and real Typst PDFs."""
import argparse
import json
from pathlib import Path
import shlex
import subprocess
import tempfile

from document import configure, opened, workspace, wait_for
from menus import point
from settings_search import copy, prefs, search
from scenes import standalone
from window_alignment import pixels, frame_check
from window_input import click, control

SOURCE = '= Tools\n#include "part.typ"\n#sys.inputs.at("test", default: "init")\n'
PROFILE = {"ltex": {"enabled": False}, "auto_save": False, "english_grammar": False}
DEFAULTS = {
    "typst": "compile --diagnostic-format short",
    "tinymist": "lsp", "tex.texlab": "", "tex.badness": "lsp",
    "tex.tectonic": "--untrusted --keep-logs --keep-intermediates --color never",
    "tex.tex_fmt": "--stdin --quiet", "tex.system_command": "",
    "tex.latexmk": "-quiet -bibtex-cond", "tex.bibtex": "-terse", "tex.biber": "",
    "ltex.command": "",
}


def tool(s, key="typst"):
    state = s.post("tool")
    assert state["tool"] == key and not s.post("state")["modal"], state
    return state


def launch(s):
    s.key("cmd+,")
    wait_for("Settings", lambda: s.focused("Settings"))
    s.button("Typst tools")
    click(s, "settings", control(s, "Compiler path and arguments"))
    return tool(s)


def field(s, key, value):
    if key:
        point(s, "tool." + key)
    s.key("cmd+a")
    if value:
        s.post("text", value)
    else:
        s.key("backspace")


def capture(s, frames, name):
    event = s.post("snapshot")
    frames.append((dict(event, label=name), s.post("controls")["controls"], "tools"))
    return event


def edits(opts, frames):
    theme = "ocean-light" if opts.interactive else "forest-dark"
    with workspace("Tools.typ", "= Sample\n", opts, profile=PROFILE, extra=("--ui-theme", theme)) as s:
        s.renderer(opts.renderer)
        owner = s.post("state")["owner"]
        editor = s.controls()["source"]
        assert not launch(s)["canSave"]
        raw = capture(s, frames, "compiler")
        named = dict(raw, path=standalone(opts, theme, "settings-compiler"))
        assert pixels(opts.binary, named) == pixels(opts.binary, raw), (named["path"], raw["path"])
        assert copy(s) == DEFAULTS["typst"]
        print("PASS compiler opened through Blood UI matches CLI image", flush=True)

        for key, bad in (("arguments", "compile 'broken"), ("arguments", "compile --diagnostic-format human"),
                         ("directory", "relative"), ("environment", '{"KEY": 4}'), ("environment", '{"A=B": "x"}')):
            field(s, key, bad)
            assert not tool(s)["valid"] and "tool.apply" not in s.controls()
            s.key("cmd+s")
            assert not tool(s)["saved"] and "typst" not in prefs(s)
            s.button("Reset command")
            assert tool(s)["valid"] and not tool(s)["edited"]
        click(s, "settings", control(s, "Custom path"))
        assert tool(s)["focus"] == "tool.program"
        for invalid in (s.path, s.path.parent, s.path.parent / "unavailable"):
            field(s, "program", str(invalid))
            s.key("cmd+s")
            result = tool(s)
            assert result["failed"] and "executable" in result["status"] and "typst" not in prefs(s), result
        s.button("Revert")
        assert not tool(s)["custom"]
        field(s, "directory", str(s.path))
        s.key("cmd+s")
        assert tool(s)["failed"] and "directory" in tool(s)["status"]
        s.button("Reset command")
        s.post("text", " --input test=discard")
        down = s.controls()["tool.apply"]
        point(s, "tool.apply", "down")
        s.post("wheel", 0, 30, 40, 80)
        s.post("pointer", "up", down["x"], down["y"])
        assert tool(s)["edited"] and "typst" not in prefs(s)
        point(s, "tool.apply", "down")
        s.post("window", "deactivate")
        s.post("window", "activate", "settings")
        s.post("pointer", "up", down["x"], down["y"])
        assert tool(s)["edited"] and "typst" not in prefs(s)
        click(s, "editor", editor, "right")
        assert any(w.get("menu") == "Editor actions" for w in s.post("windows")["windows"])
        s.post("window", "key", "editor", "escape")
        s.post("window", "key", "editor", "cmd+n")
        assert s.post("state")["owner"] != owner and tool(s)["edited"]
        s.key("escape")
        assert s.post("tool")["tool"] is None and "typst" not in prefs(s)
        s.key("cmd+w")
        assert len(s.post("state")["chrome"]["tabs"]) == 2
        s.key("cmd+w")
        assert s.source() == s.path.read_text() and s.post("state")["owner"] == owner
        print("PASS invalid paths, quotes, environment, stale release, immediate editor input and cancel", flush=True)

        launch(s)
        s.post("resize", 360, 280)
        assert s.controls()["tool.arguments"]["height"] == 62
        capture(s, frames, "small-compiler")
        for name in ("directory", "environment", "arguments"):
            s.key("tab")
            active = "tool." + name
            assert tool(s)["focus"] == active
            at = s.controls()[active]
            assert at["y"] - at["height"]/2 >= 40 and at["y"] + at["height"]/2 <= 192
        s.key("shift+tab")
        assert tool(s)["focus"] == "tool.environment"
        s.post("text", '{"NAME":"local"}')
        capture(s, frames, "small-environment")
        s.post("resize", 730, 560)
        s.key("escape")
        for key, value in DEFAULTS.items():
            search(s, key)
            s.key("return")
            if not s.post("tool")["tool"]:
                s.key("return")
            assert tool(s, key)["valid"], key
            if value:
                assert copy(s) == value, key
            else:
                field(s, "arguments", "")
                assert not tool(s, key)["edited"], key
            if key in ("tex.biber", "tex.tectonic", "ltex.command"):
                capture(s, frames, key)
            if key in ("tex.latexmk", "tex.bibtex", "tex.biber"):
                assert "tool.environment" not in s.controls()
            if key in ("ltex.command", "tex.system_command"):
                assert "tool.mode" not in s.controls()
            s.key("escape")
        assert "typst" not in prefs(s)
        s.key("cmd+w")
        print("PASS all 11 command forms, tab order, focus after resize and profile preservation", flush=True)

def concurrent(opts, frames):
    with workspace("Draft.typ", "= Concurrency\n", opts, profile=PROFILE) as s:
        s.renderer(opts.renderer)
        launch(s)
        s.post("text", " --input from=first")
        s.post("window", "key", "editor", "cmd+shift+n")
        launch(s)
        s.post("text", " --input from=second")
        s.key("cmd+s")
        assert tool(s)["saved"]
        s.key("cmd+w")
        s.key("cmd+shift+w")
        wait_for("first document", lambda: s.focused(s.path.name))
        s.post("window", "activate", "settings")
        assert tool(s)["stale"] and "tool.apply" not in s.controls()
        capture(s, frames, "conflicting-command")
        s.key("cmd+s")
        assert copy(s).endswith("from=first") and prefs(s)["typst"]["command"]["argv"].endswith("from=second")
        s.button("Reload")
        assert not tool(s)["stale"] and copy(s).endswith("from=second")
        s.key("cmd+w")
        assert s.source() == s.path.read_text()
        print("PASS other-window save retains a stale draft and reload reads the winning command", flush=True)


def compiler(opts, frames):
    toolchain = subprocess.check_output([opts.binary, "--check-toolchain"], text=True, timeout=10)
    binary = next(line.split(None, 1)[1] for line in toolchain.splitlines() if line.startswith("typst "))
    with tempfile.TemporaryDirectory(prefix="ttt command ") as folder:
        root = Path(folder).resolve()
        run = root / "working directory"
        run.mkdir()
        path = root / "Main.typ"
        part = root / "part.typ"
        path.write_text(SOURCE)
        part.write_text("On disk.")
        helper = run / "compiler with spaces"
        receipt = run / "receipt"
        helper.write_text(f"""#!/bin/sh
printf '%s\\n' "$PWD" "$TEST_VALUE" "$@" > {shlex.quote(str(receipt))}
exec {shlex.quote(binary)} "$@"
""")
        helper.chmod(0o700)
        profile = {**PROFILE, "typst": {"future": 7, "command": {"other": True}}}
        (root / "prefs").mkdir()
        (root / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(profile)}))
        arguments = "watch --diagnostic-format short --input 'test=draft edition'"
        env = '{"TEST_VALUE":"custom settings"}'
        with opened(path, opts, root) as s:
            s.renderer(opts.renderer)
            launch(s)
            s.button("Custom path")
            for i, value in enumerate((str(helper), arguments, str(run), env)):
                if i:
                    s.key("tab")
                field(s, "", value)
            assert not receipt.exists() and tool(s)["canSave"]
            assert "custom settings" not in json.dumps(s.post("controls")) + json.dumps(tool(s))
            click(s, "settings", s.controls()["tool.apply"])
            assert tool(s)["saved"] and "tool.apply" not in s.controls()
            expected = {"mode": "Custom", "custom_path": str(helper), "future": 7,
                        "command": {"argv": arguments, "directory": str(run), "environment": env, "other": True}}
            assert prefs(s)["typst"] == expected
            s.key("cmd+w")
            for alter in (False, True):
                if alter:
                    s.post("open", str(part))
                    s.replace("Unsaved.")
                    s.post("open", str(path))
                s.trigger("build.compile")
                assert s.post("wait", "export", 30000)["exported"]
                logged = receipt.read_text().splitlines()
                assert Path(logged[0]).samefile(run)
                assert logged[1:8] == ["custom settings", "compile", "--diagnostic-format", "short", "--input",
                                       "test=draft edition", "--root"], logged
                pdf = path.with_suffix(".pdf")
                actual = subprocess.check_output(["pdftotext", pdf, "-"], text=True, timeout=8)
                assert "draft edition" in actual and ("Unsaved." if alter else "On disk.") in actual, actual
                assert path.read_text() == s.source() == SOURCE and part.read_text() == "On disk."
            s.post("open", str(part))
            s.replace(part.read_text())
            s.post("open", str(path))
        with opened(path, opts, root) as s:
            s.renderer(opts.renderer)
            assert launch(s)["custom"] and prefs(s)["typst"] == expected
            point(s, "tool.reset")
            assert copy(s) == DEFAULTS["typst"] and tool(s)["custom"]
            capture(s, frames, "reset-arguments")
            s.key("cmd+s")
            assert tool(s)["saved"]
            expected["command"].update(argv=DEFAULTS["typst"], directory="", environment="{}")
            assert prefs(s)["typst"] == expected
            s.button("Automatic")
            s.key("cmd+s")
            expected["mode"] = "Bundled"
            assert tool(s)["saved"] and prefs(s)["typst"] == expected
            s.key("cmd+w")
        print("PASS literal arguments, custom directory, real PDF, unsaved includes, restart and scoped reset", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    options.renderer = "Tinymist" if options.interactive else "PDFium"
    captures = []
    edits(options, captures)
    concurrent(options, captures)
    compiler(options, captures)
    frame_check(options, captures, "tools")
