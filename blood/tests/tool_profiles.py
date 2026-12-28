"""Check reversible Problems presets with real settings files and hidden UI."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import tempfile

from document import configure, opened, wait_for
from menus import menu, closed
from settings_search import prefs, search, capture
from window_input import click
from window_alignment import frame_check

SOURCE = "= Grammar\nA paragraph about a semigroup.\n"
CONFIG = {"language": "en-US", "dictionary": {"en-US": ["MyIdentifier"], "en-GB": ["MyOtherWord"]},
          "additionalRules": {"motherTongue": "fr-FR"}, "hiddenFalsePositives": {"en-US": ["notice"]},
          "latex": {"commands": {"\\custom{}": "ignore"}}, "ltex-ls": {"logLevel": "warning"},
          "bibtex": {"fields": {"journal": True}}, "future": {"key": "β"}}
BASE = {"ltex": {"enabled": False, "mode": "Custom", "executable": "/bin/echo",
                 "command": {"argv": "--keep"}, "configuration": CONFIG, "follow_document_language": False},
        "writing_language": "american", "english_grammar": False, "harper_dictionary": "Rosenblatt\n",
        "harper_ignore_capitalized_names": True, "auto_save": False}


def profiles(s):
    return s.post("settings")["profiles"]


def choose(s, title, level):
    row = search(s, title)
    assert row["selected"] == title, row
    s.key("return")
    s.key("return")
    state = menu(s, title)
    assert state["count"] == 2, state
    click(s, "settings", s.controls()["menu.item." + level])
    closed(s)


def untouched(s):
    current = prefs(s)
    for name in BASE:
        if name != "ltex":
            assert current[name] == BASE[name]
    ltex = deepcopy(current["ltex"])
    config = ltex.pop("configuration")
    assert ltex == {k: v for k, v in BASE["ltex"].items() if k != "configuration"}
    assert config.pop("enabledRules") == {}
    config.pop("disabledRules")
    config["additionalRules"].pop("enablePickyRules")
    assert config == CONFIG
    assert s.path.read_text() == SOURCE
    assert not s.post("state")["modal"]


def writing(opts, frames):
    with tempfile.TemporaryDirectory(prefix="ttt profiles ") as folder:
        root = Path(folder).resolve()
        src = root / "Writing.typ"
        src.write_text(SOURCE)
        target = root / "prefs/app.ron"
        target.parent.mkdir()
        target.write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(BASE)}))
        with opened(src, opts, root) as s:
            s.renderer(opts.renderer)
            s.select(2, 7)
            s.key("cmd+,")
            wait_for("Settings", lambda: s.focused("Settings"))
            assert profiles(s)["ltex"] == "Custom" and profiles(s)["harper"] == "Normal"
            choose(s, "LTeX+ rule presets", "Verbose")
            assert profiles(s)["ltex"] == "Verbose" and profiles(s)["harper"] == "Normal"
            assert prefs(s)["ltex"]["configuration"]["disabledRules"] == {}
            untouched(s)
            capture(s, frames, "writing-verbose")
            before = target.read_bytes()
            choose(s, "LTeX+ rule presets", "Verbose")
            assert target.read_bytes() == before
            choose(s, "Harper rule presets", "Verbose")
            assert prefs(s)["harper_rule_overrides"] == {} and profiles(s)["harper"] == "Verbose"
            untouched(s)
            s.key("cmd+w")
            assert s.source() == SOURCE and s.selection() == [2, 7]
        with opened(src, opts, root) as s:
            s.renderer(opts.renderer)
            s.key("cmd+,")
            assert profiles(s)["ltex"] == profiles(s)["harper"] == "Verbose"
            choose(s, "LTeX+ rule presets", "Normal")
            assert profiles(s)["ltex"] == "Normal" and profiles(s)["harper"] == "Verbose"
            assert "TOO_LONG_SENTENCE" in prefs(s)["ltex"]["configuration"]["disabledRules"]["en-US"]
            choose(s, "Harper rule presets", "Normal")
            assert profiles(s)["harper"] == "Normal" and prefs(s)["harper_rule_overrides"]["LongSentences"] is False
            untouched(s)
            capture(s, frames, "writing-normal")
            s.key("cmd+w")
            assert s.source() == SOURCE
        print("PASS reversible LTeX+ and Harper presets, restart, preserved locale, dictionary, command and selection", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    options.renderer = "Tinymist" if options.interactive else "PDFium"
    frames = []
    writing(options, frames)
    frame_check(options, frames, "profiles")
