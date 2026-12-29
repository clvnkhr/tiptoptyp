"""Verify every Rust shortcut and exercise scopes in the private UI."""
import argparse

from document import configure, workspace, wait_for
from equations import CONFIG, DOC, END
from menus import closed, menu
from parity import shortcuts, shortcut_defaults
from settings_search import prefs, search, owner
from window_input import control, click
from window_alignment import frame_check

BASE = {**CONFIG, "auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}
TEX = DOC + r"Before \((α)\) and \ref{eq:a}. $A \to^{n}_{i} B$" + END
OPEN = "quick_fix.open_math"
MATH = "quick_fix.math.option_1"
RULE = "quick_fix.rule.reference_ties"


def keys(s):
    return s.post("shortcuts")["shortcuts"]


def choice(s, identity, action):
    search(s, "shortcut." + identity)
    s.key("enter")
    assert s.post("menu")["menu"]["action"] == "shortcut." + identity
    click(s, "settings", control(s, action))


def change(s, identity, chord):
    choice(s, identity, "Change shortcut…")
    assert s.post("shortcuts")["recording"] == "shortcut." + identity
    s.key(chord)
    assert not s.post("shortcuts")["recording"]
    closed(s)


def shot(s, frames, label, heading=""):
    frames.append((dict(s.post("snapshot"), label=label), s.post("controls")["controls"], heading))


def editor(opts, frames):
    with workspace("Bindings.typ", "= Bindings\n", opts, profile=BASE, extra=("--ui-theme", "ocean-light")) as s:
        s.renderer(opts.renderer)
        s.select(2, 6)
        before = owner(s)
        s.key("cmd+,")
        defaults = shortcut_defaults()
        current = keys(s)
        assert current["build.refresh_preview"] == ""
        for identity in shortcuts():
            assert current[identity] == defaults[identity], (identity, current.get(identity), defaults[identity])
        print("PASS 147 active Rust action IDs and Mac default bindings in Settings", flush=True)
        s.button("TeX tools")
        s.button("Quick Fix keys")
        assert s.post("settings")["focus"] == "settings.shortcut." + RULE
        shot(s, frames, "fix-keys", "settings")
        choice(s, "file.save", "Change shortcut…")
        s.key("shift+j")
        assert s.post("shortcuts")["invalid"] and prefs(s).get("shortcut_overrides") is None
        s.key("escape")
        assert keys(s) == current
        choice(s, "file.save", "Change shortcut…")
        s.key("backspace")
        assert keys(s)["file.save"] == ""
        choice(s, "file.save", "Reset to default")
        assert keys(s) == current
        choice(s, OPEN, "Change shortcut…")
        shot(s, frames, "record", "title")
        s.button("Cancel capture")
        assert keys(s) == current
        change(s, OPEN, "z")
        change(s, MATH, "z")
        assert keys(s)[MATH] == keys(s)[OPEN] == "Z"
        choice(s, OPEN, "Choose or swap key…")
        shot(s, frames, "swap", "settings")
        s.key("home")
        s.key("down")
        s.key("enter")
        assert keys(s)["quick_fix.inline"] == "Z" and keys(s)[OPEN] == "1" and keys(s)[MATH] == "Z"
        choice(s, OPEN, "Reset Quick Fix keys")
        assert keys(s)["quick_fix.inline"] == "1" and keys(s)[OPEN] == "0" and keys(s)[MATH] == "Z"
        choice(s, MATH, "Reset math and bracket keys")
        assert keys(s) == current
        change(s, "dialog.back", "primary+n")
        assert keys(s)["dialog.back"] == "Primary+N" and keys(s)["file.new"] == ""
        assert prefs(s)["shortcut_overrides"]["file.new"] is None
        choice(s, "dialog.back", "Reset to default")
        choice(s, "file.new", "Reset to default")
        assert keys(s) == current
        change(s, "edit.find", "ctrl+shift+f")
        s.key("cmd+w")
        assert owner(s) == before
        s.key("cmd+f")
        assert "find.query" not in s.controls()
        s.key("ctrl+shift+f")
        assert "find.query" in s.controls()
        s.key("escape")
        s.key("cmd+,")
        choice(s, "edit.find", "Reset to default")
        assert keys(s) == current
        s.key("cmd+w")
        assert s.source() == s.path.read_text()
        print("PASS recording, validation, cancel, disable, Quick Fix swap, group reset and live app reassignment", flush=True)

    with workspace("Reassigned.typ", "= Window\n", opts, profile={
            **BASE, "shortcut_overrides": {"edit.find": "Primary+Shift+W"}}) as s:
        s.renderer(opts.renderer)
        s.key("cmd+shift+w")
        assert "find.query" in s.controls()
        s.key("escape")
        assert s.source() == s.path.read_text()
        print("PASS window close no longer intercepts its reassigned shortcut", flush=True)


def quick(s, at):
    s.select(at)
    s.key("cmd+period")
    wait_for("TeX Quick Fix", lambda: s.menu_open("TeX Quick Fix"))
    return menu(s, "TeX Quick Fix")


def tex(opts, frames):
    custom = {OPEN: "Z", MATH: "Z", "quick_fix.math.option_2": "Alt+2", "quick_fix.toggle_arrow": "Ctrl+Shift+9",
              "dialog.accept": "Primary+Enter", "dialog.cancel": "Ctrl+Escape", "dialog.back": "Alt+Backspace",
              RULE: "F6", "quick_fix.size_brackets": "Primary+Shift+B"}
    with workspace("Chords.tex", TEX, opts, profile={**BASE, "shortcut_overrides": custom},
                   extra=("--ui-theme", "forest-dark")) as s:
        s.renderer("PDFium")
        at = TEX.index("α")
        first = quick(s, at)
        shot(s, frames, "quick")
        s.key("0")
        assert menu(s, "TeX Quick Fix")["ticket"] == first["ticket"]
        s.post("text", "z")
        menu(s, "Convert math")
        s.key("backspace")
        menu(s, "Convert math")
        s.key("alt+backspace")
        assert menu(s, "TeX Quick Fix")["ticket"] != first["ticket"]
        s.key("z")
        shot(s, frames, "math")
        s.key("1")
        menu(s, "Convert math")
        s.key("z")
        assert s.source() == TEX.replace(r"\((α)\)", r"\[(α)\]")
        s.key("cmd+z")
        quick(s, at)
        s.key("cmd+shift+b")
        menu(s, "Convert brackets")
        s.key("alt+2")
        assert s.source() == TEX.replace("(α)", r"\left(α\right)")
        s.key("cmd+z")
        quick(s, at)
        s.key("r")
        menu(s, "TeX Quick Fix")
        s.key("f6")
        assert s.source() == TEX.replace(r"and \ref", r"and~\ref")
        s.key("cmd+z")
        for accept in (False, True):
            quick(s, TEX.index(r"\to") + 1)
            s.key("ctrl+shift+9")
            wait_for("arrow review", lambda: s.focused("Review changes"))
            s.key("escape")
            s.key("enter")
            assert s.focused("Review changes")
            s.key("cmd+enter" if accept else "ctrl+escape")
            if accept:
                assert r"\xrightarrow[i]{n}" in s.source()
                s.key("cmd+z")
            assert s.source() == TEX
        quick(s, at)
        s.key("ctrl+escape")
        closed(s)
        assert TEX == s.path.read_text() == s.source()
        print("PASS independent nested bindings, omitted bracket slot, command chord, function key, dialog accept, back, cancel and undo", flush=True)

    with workspace("Review.tex", TEX, opts, profile={
            **BASE, "shortcut_overrides": {"dialog.accept": "J", "dialog.cancel": "Z"}}) as s:
        s.renderer("PDFium")
        for c in ("z", "j"):
            quick(s, TEX.index(r"\to") + 1)
            s.key("4")
            wait_for("arrow review", lambda: s.focused("Review changes"))
            s.post("text", c)
            if c == "j":
                assert r"\xrightarrow[i]{n}" in s.source()
                s.key("cmd+z")
            assert s.source() == TEX
        print("PASS unmodified review keys through native text input", flush=True)

    with workspace("Disabled.tex", TEX, opts, profile={**BASE, "shortcut_overrides": {OPEN: None, RULE: None}}) as s:
        s.renderer("PDFium")
        first = quick(s, TEX.index("α"))
        s.key("0")
        s.post("text", "r")
        assert menu(s, "TeX Quick Fix")["ticket"] == first["ticket"]
        s.button("menu.item.refactor.math")
        menu(s, "Convert math")
        s.key("backspace")
        menu(s, "TeX Quick Fix")
        s.key("escape")
        assert s.source() == TEX
        print("PASS disabled bindings leave pointer actions available", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    options.renderer = "Tinymist" if options.interactive else "PDFium"
    frames = []
    editor(options, frames)
    if not options.interactive:
        tex(options, frames)
    frame_check(options, frames, "shortcuts")
