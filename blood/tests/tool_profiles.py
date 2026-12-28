"""Check reversible Problems presets with real settings files and hidden UI."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import tempfile

from document import configure, opened, wait_for, workspace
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


def choose(s, title, level, *, invalid=False):
    row = search(s, title)
    assert row["selected"] == title, row
    s.key("return")
    s.key("return")
    state = menu(s, title)
    assert state["count"] == 2, state
    click(s, "settings", s.controls()["menu.item." + level])
    if invalid:
        wait_for("refused preset", lambda: s.focused("Could not apply preset"))
        s.key("escape")
        wait_for("return to Settings", lambda: s.focused("Settings"))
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


TEX = {"show_underfull_box_warnings": False, "texlab_enabled": False, "diagnostics": False, "lint": False,
       "badness_ignored_codes": ["example"], "texlab_ignored_codes": ["unused"],
       "texlab_configuration": {"other": 12, "texlab": {"hover": {"symbols": "none"},
           "diagnostics": {"ignoredPatterns": ["^other$"], "allowedPatterns": ["E.*"], "extra": True}}},
       "biber": {"arguments": "--keep"}, "custom": "preserve"}
TINY = {"formatterPrintWidth": 98, "lint": {"enabled": False, "when": "onType", "extra": 7}}
TITLES = {"tinymist": "Tinymist", "texlab": "TexLab", "tex_engine": "TeX engine",
          "tectonic": "Tectonic", "badness": "Badness"}
ALL = "All diagnostic presets"


def verify(s, level):
    states = profiles(s)
    assert set(states) == set(TITLES) | {"all", "ltex", "harper"} and set(states.values()) == {level}, states
    data = prefs(s)
    assert data["tinymist_configuration"] == {**TINY, "lint": {**TINY["lint"], "enabled": level == "Verbose"}}
    tex = data["tex"]
    assert tex["show_underfull_box_warnings"] == (level == "Verbose") and tex["texlab_ignored_codes"] == []
    patterns = [] if level == "Verbose" else ["^Unused label$", "^Unused entry$"]
    assert tex["texlab_configuration"]["texlab"]["diagnostics"] == {
        "allowedPatterns": [], "ignoredPatterns": patterns, "extra": True}
    assert len(tex["badness_ignored_codes"]) == (0 if level == "Verbose" else 12)
    for key in ("texlab_enabled", "diagnostics", "lint", "custom", "biber"):
        assert tex[key] == TEX[key]
    assert tex["texlab_configuration"]["texlab"]["hover"] == {"symbols": "none"}
    assert tex["texlab_configuration"]["other"] == 12
    untouched(s)


def combined(opts, frames):
    profile = {**BASE, "tex": TEX, "tinymist_configuration": TINY}
    with workspace("Diagnostics.typ", SOURCE, opts, profile=profile) as s:
        s.renderer(opts.renderer)
        s.key("cmd+,")
        initial = profiles(s)
        assert initial["texlab"] == initial["badness"] == initial["all"] == "Custom"
        for name, title in TITLES.items():
            value = "Normal" if name == "tectonic" else "Verbose"
            choose(s, title + " rule presets", value)
            state = profiles(s)
            assert state[name] == value and state["all"] == "Custom", state
            assert state["tectonic"] == state["tex_engine"]
        capture(s, frames, "tex-presets")
        for level in ("Verbose", "Normal", "Verbose"):
            choose(s, ALL, level)
            verify(s, level)
            s.renderer(opts.renderer)
            before = (s.path.parent / "prefs/app.ron").read_bytes()
            choose(s, ALL, level)
            assert before == (s.path.parent / "prefs/app.ron").read_bytes()
        capture(s, frames, "all-presets")
        s.key("cmd+w")
        assert s.source() == SOURCE
        print("PASS all six diagnostic presets, shared TeX switches, one change, repetition and untouched options", flush=True)

    for invalid in ({"tex": {**TEX, "texlab_configuration": {"texlab": {"diagnostics": False}}}},
                    {"tex": {**TEX, "texlab_configuration": {"texlab": []}}}):
        with workspace("Invalid.typ", SOURCE, opts, profile={**profile, **invalid}) as s:
            s.renderer(opts.renderer)
            s.key("cmd+,")
            initial = profiles(s)
            before = (s.path.parent / "prefs/app.ron").read_bytes()
            choose(s, ALL, "Verbose", invalid=True)
            assert profiles(s) == initial and before == (s.path.parent / "prefs/app.ron").read_bytes()
            s.key("cmd+w")
            assert s.source() == SOURCE
    print("PASS malformed TexLab parent and diagnostics sections prevent all edits and preserve exact settings bytes", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    options.renderer = "Tinymist" if options.interactive else "PDFium"
    frames = []
    combined(options, frames)
    writing(options, frames)
    frame_check(options, frames, "profiles")
