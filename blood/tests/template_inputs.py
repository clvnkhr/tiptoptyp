"""Check independent Typst export inputs, Tinymist pages and their private search PDF."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from document import configure, workspace, wait_for, opened
from preview_find import matches
from settings_search import prefs, search, copy

SOURCE = '''#set page(width: 310pt, height: 230pt, margin: 24pt)
#let mode = sys.inputs.at("mode", default: "missing")
#let test = sys.inputs.at("pair", default: "missing")
#let note = sys.inputs.at("note", default: "missing")
= Report
The current edition is #mode.
#if test == "a=b" and note == "two words" {
  pagebreak()
  [The options were supplied.]
}
'''
PROFILE = {
    "tinymist_configuration": {"typstExtraArgs": ["--input", "mode=draftproof", "--input=pair=a=b",
                                                 "--input=note=two words"], "futureExtension": {"v": 7}},
    "typst": {"command": {"argv": "compile --diagnostic-format short --input mode=exportproof "
                                   "--input=pair=a=b --input 'note=two words'"}},
    "auto_save": False, "ltex": {"enabled": False}, "english_grammar": False,
}


def check_profile(opts):
    with tempfile.TemporaryDirectory() as root:
        path = Path(root) / "app.ron"
        for config in ({"typstExtraArgs": ["--input"]}, {"typstExtraArgs": ["other.typ"]},
                       {"typstExtraArgs": ["--input==bad"]}, {"typstExtraArgs": [False]},
                       {"typstExtraArgs": ["--input=x=\0"]}, {"typstExtraArgs": ["--root=/"]},
                       {"preview": {}}, {"compileStatus": False}, {"customizedShowDocument": True},
                       {"tinymist": {}}, {"lint": {"when": "yes"}}):
            raw = json.dumps({"tiptoptyp.settings.v1": json.dumps({"tinymist_configuration": config})})
            path.write_text(raw)
            r = subprocess.run([opts.binary, "--check-settings", path], capture_output=True, text=True, timeout=5)
            assert r.returncode == 1 and "tinymist_configuration" in r.stderr and path.read_text() == raw, (config, r)
            if "typstExtraArgs" in config:
                assert "KEY=VALUE" in r.stderr
    print("PASS invalid input and managed key rejection without writing the profile", flush=True)


def preview(s, opts, count=2):
    response = s.post("wait", "preview", 20000)["preview"]
    assert response["painted"] and response["count"] == count and response["renderer"] == opts.renderer, response
    print("Renderer", opts.renderer, response["count"], "pages", flush=True)


def find(s, expected):
    s.post("focus", "preview")
    s.key("cmd+f")
    for text in ("exportproof", "draftproof", "secondproof", "missing"):
        s.key("cmd+a")
        s.post("text", text)
        matches(s, text, int(text == expected))
    s.key("escape")
    s.post("focus", "source")


def pages(opts):
    with workspace("Project name.typ", SOURCE, opts, profile=PROFILE) as s:
        preview(s, opts)
        if opts.capture:
            s.snapshot(opts.renderer + " template")
        find(s, "draftproof" if opts.interactive else "exportproof")
        s.trigger("build.toggle_automatic_compilation")
        s.replace(SOURCE + "\n#pagebreak()\nAppendix\n")
        assert s.post("state")["preview"]["count"] == 2
        s.trigger("build.toggle_automatic_compilation")
        preview(s, opts, 3)
        find(s, "draftproof" if opts.interactive else "exportproof")
        s.replace(SOURCE)
        preview(s, opts)
        assert not list(s.path.parent.glob("*.pdf"))
        s.trigger("build.compile")
        assert s.post("wait", "export", 30000)["exported"]
        text = subprocess.check_output(["pdftotext", s.path.with_suffix(".pdf"), "-"], text=True, timeout=8)
        assert "exportproof" in text and "draftproof" not in text and "The options were supplied" in text
        assert s.source() == s.path.read_text() == SOURCE
        assert prefs(s)["tinymist_configuration"] == PROFILE["tinymist_configuration"]
        print("PASS split arguments, embedded spaces and equals, pause, resume, private Find and separate PDF export", flush=True)


def configure_again(opts):
    with tempfile.TemporaryDirectory(prefix="ttt inputs ") as folder:
        root = Path(folder).resolve()
        path = root / "Draft.typ"
        path.write_text(SOURCE)
        (root / "prefs").mkdir()
        profile = root / "prefs/app.ron"
        profile.write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(PROFILE)}))
        with opened(path, opts, root) as s:
            preview(s, opts)
            s.key("cmd+,")
            assert search(s, "typstExtraArgs")["selected"] == "Tinymist configuration"
            s.button("settings.json")
            s.button("settings.json.editor")
            config = json.loads(copy(s))
            config["tinymist_configuration"]["typstExtraArgs"] = ["unrelated.typ"]
            s.post("text", json.dumps(config))
            assert not s.post("settings")["json"]["valid"] and "settings.json.save" not in s.controls()
            s.key("cmd+s")
            assert prefs(s)["tinymist_configuration"] == PROFILE["tinymist_configuration"]
            args = ["--input=mode=secondproof", "--input=pair=a=b", "--input", "note=two words"]
            config["tinymist_configuration"]["typstExtraArgs"] = args
            s.key("cmd+a")
            s.post("text", json.dumps(config))
            assert s.post("settings")["json"]["canSave"]
            s.key("cmd+s")
            wait_for("save valid template inputs", lambda: s.post("settings")["json"]["saved"])
            s.key("cmd+w")
            preview(s, opts)
            find(s, "secondproof" if opts.interactive else "exportproof")
            assert prefs(s)["tinymist_configuration"] == config["tinymist_configuration"]
        with opened(path, opts, root) as s:
            preview(s, opts)
            find(s, "secondproof" if opts.interactive else "exportproof")
            assert prefs(s)["tinymist_configuration"] == config["tinymist_configuration"]
        assert path.read_text() == SOURCE and not list(root.glob("*.pdf"))
        print("PASS Settings validation, live restart, preserved custom keys and fresh process", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    opts.renderer = "Tinymist" if opts.interactive else "PDFium"
    check_profile(opts)
    pages(opts)
    configure_again(opts)
