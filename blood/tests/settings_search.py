"""Settings keyboard, pointer, marker and draft journeys without desktop input."""
import argparse
import json
import sys

from document import ROOT, configure, workspace, wait_for
from window_alignment import PROFILE, SOURCE, frame_check

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_comment_controls_journeys import (COMMENT_MARKER_TARGETS, COMMENT_SETTINGS_QUERIES,
    CUSTOM_COMMENT_MARKERS, DEFAULT_COMMENT_MARKERS)


def prefs(s):
    path = s.path.parent / "prefs/app.ron"
    return json.loads(json.loads(path.read_text())["tiptoptyp.settings.v1"])


def capture(s, frames, label):
    controls = s.post("controls")["controls"]
    frames.append((dict(s.post("snapshot"), label=label), controls, "settings"))


def search(s, query):
    s.key("cmd+f")
    assert s.post("settings")["focus"] == "settings.search"
    s.key("cmd+a")
    s.post("text", query)
    state = s.post("settings")
    assert state["query"] == query and state["results"] > 0, state
    return state


def owner(s):
    state = s.post("state")
    return (state["owner"], state["chrome"]["tabs"], state["selection"],
            state["preview"]["renderer"], state["preview"]["count"], s.source(), s.path.read_bytes())


def choose(s, name):
    c = s.controls()[name]
    s.post("click", c["x"], c["y"])


def copy(s):
    s.key("cmd+a")
    s.key("cmd+c")
    return s.post("clipboard")["clipboard"]


def markers(opts, frames):
    with workspace("Markers.typ", SOURCE, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(8, 6)
        original = owner(s)
        initial = prefs(s)
        s.key("cmd+,")
        s.post("resize", 1100, 900)
        s.button("Comment controls")

        def visible():
            fields = s.controls()
            for name in COMMENT_MARKER_TARGETS:
                assert fields[name]["height"] >= 27 and fields[name]["width"] > 80, fields[name]
            assert owner(s) == original

        def values(config, write=False):
            visible()
            for key, text in zip(COMMENT_MARKER_TARGETS, (v for pair in config.values() for v in pair)):
                choose(s, key)
                assert s.post("settings")["focus"] == key
                if write:
                    s.key("cmd+a")
                    s.post("text", text)
                assert copy(s) == text, (key, text, s.post("clipboard"))
        values(DEFAULT_COMMENT_MARKERS)
        for query in COMMENT_SETTINGS_QUERIES:
            assert search(s, query)["selected"] == "Comment controls"
            s.key("enter")
            visible()
        assert prefs(s) == initial
        print("PASS comment_controls_settings, six copy receipts, four literal searches and unchanged preferences and source", flush=True)
        s.post("resize", 730, 560)
        capture(s, frames, "markers")
        s.key("cmd+a")
        s.post("text", "diag:off")
        assert prefs(s) == initial
        s.button("Writing")
        s.button("Comment controls")
        choose(s, COMMENT_MARKER_TARGETS[0])
        assert copy(s) == "diag:off" and prefs(s) == initial
        capture(s, frames, "invalid")
        values(CUSTOM_COMMENT_MARKERS, write=True)
        s.key("cmd+w")
        def applied(config):
            return {group: {"off": a, "on": b} for group, (a, b) in config.items()}
        wait_for("custom markers", lambda: prefs(s).get("comment_controls") == applied(CUSTOM_COMMENT_MARKERS))
        s.key("cmd+,")
        assert search(s, "layout:pause")["selected"] == "Comment controls"
        s.button("Open Comment controls")
        values(CUSTOM_COMMENT_MARKERS)
        s.post("resize", 390, 320)
        s.key("tab")
        assert s.post("settings")["focus"] == COMMENT_MARKER_TARGETS[0]
        for key in COMMENT_MARKER_TARGETS:
            assert key in s.controls() and s.post("settings")["focus"] == key
            if key != COMMENT_MARKER_TARGETS[-1]:
                s.key("tab")
        capture(s, frames, "compact-marker")
        s.post("wheel", 0, 500)
        choose(s, "settings.comments.reset")
        s.post("resize", 730, 560)
        values(DEFAULT_COMMENT_MARKERS)
        s.key("cmd+w")
        wait_for("default markers", lambda: prefs(s)["comment_controls"] == applied(DEFAULT_COMMENT_MARKERS))
        assert owner(s) == original
        print("PASS invalid marker draft, all custom pairs, reopening, compact keyboard traversal, restore defaults", flush=True)


def browsing(opts, frames):
    with workspace("Preferences.typ", SOURCE, opts, profile={**PROFILE, "line_wrap": True}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(10, 5)
        original = owner(s)
        s.key("cmd+,")
        s.key("cmd+n")
        s.key("cmd+5")
        assert owner(s) == original
        assert search(s, "backend")["selected"] == "Typst renderer"
        s.key("cmd+f")
        for group in ("Appearance", "Editor", "Writing", "Grammar & spelling", "Typst tools", "TeX tools", "Autofixing", "Resources"):
            s.button(group)
            state = s.post("settings")
            assert state["query"] == "backend" and state["group"] == group and state["results"] == 0
            assert s.post("frame")["frame"]["size"] == [730, 560]
        assert search(s, "line")["selected"] == "Line numbers"
        s.key("down")
        assert s.post("settings")["selected"] == "Wrap lines"
        capture(s, frames, "results")
        s.key("enter")
        assert s.post("settings")["focus"] == "settings.line_wrap" and prefs(s)["line_wrap"]
        capture(s, frames, "focused")
        s.key("space")
        wait_for("focused toggle", lambda: not prefs(s)["line_wrap"])
        for group in ("Writing", "Editor"):
            s.button(group)
            assert s.post("settings")["query"] == "line" and not prefs(s)["line_wrap"]
        s.key("cmd+f")
        s.key("enter")
        assert s.post("settings")["focus"] == "settings.line_wrap"
        s.key("space")
        wait_for("restored toggle", lambda: prefs(s)["line_wrap"])
        for query, group, key in (
                ("tex-fmt", "TeX tools", "tex.formatter"), ("backend", "Preview", "preview_preference"),
                ("Harper", "Grammar & spelling", "english_grammar"), ("LTeX", "Grammar & spelling", "ltex.enabled"),
                ("compiler", "Typst tools", "typst"), ("label prefixes", "TeX tools", "tex_label_prefixes"),
                ("formatterProseWrap", "Typst tools", "tinymist_configuration"),
                ("dark images", "Appearance", "dark_images"), ("appearance", "Appearance", "interface_theme")):
            search(s, query)
            s.key("enter")
            state = s.post("settings")
            assert state["group"] == group and state["query"] == query and state["focus"] == "settings."+key, state
            assert state["highlight"] and s.post("frame")["frame"]["size"] == [730, 560]
            if key in ("tex.formatter", "dark_images"):
                capture(s, frames, key)
        wait_for("transient highlight expires", lambda: not s.post("settings")["highlight"], 5)
        assert s.post("settings")["focus"] == "settings.interface_theme"
        s.post("resize", 410, 320)
        search(s, "line")
        for _ in range(15):
            s.key("down")
        s.key("up")
        selection = s.post("settings")["selected"]
        assert any(c["hint"] == "Open "+selection for c in s.post("controls")["controls"])
        capture(s, frames, "compact-search")
        s.button("settings.group")
        s.post("text", "Writing")
        s.button("Writing")
        state = s.post("settings")
        assert state["group"] == "Writing" and state["query"] == "line" and state["selected"] == selection
        s.key("cmd+w")
        assert owner(s) == original
        print("PASS settings_search, ranked keyboard controls, category and query retention, compact scroll, transient highlights and document ownership", flush=True)


def drafts(opts, frames):
    profile = {**PROFILE, "writing_language": "british", "line_wrap": True, "test_future": {"value": "β"}}
    with workspace("Json.typ", SOURCE, opts, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        original = owner(s)
        s.key("cmd+,")
        search(s, "appearance")
        s.key("enter")
        size = s.post("frame")["frame"]["size"]

        def toggle(show):
            choose(s, "settings.json")
            wait_for("JSON visibility", lambda: s.post("settings")["json"]["visible"] == show)
            assert s.post("frame")["frame"]["size"] == size
            return s.post("settings")["json"]

        def edit(value):
            choose(s, "settings.json.editor")
            s.key("cmd+a")
            s.post("text", value)
            return s.post("settings")["json"]

        first = toggle(True)
        assert first["valid"]
        assert not edit("{broken")["valid"]
        s.key("cmd+z")
        restored = s.post("settings")["json"]
        assert restored["valid"] and restored["bytes"] == first["bytes"] and not restored["edited"]
        s.key("cmd+shift+z")
        assert not s.post("settings")["json"]["valid"]
        assert "settings.json.save" not in s.controls()
        s.key("cmd+s")
        capture(s, frames, "json-invalid")
        toggle(False)
        for group in ("Editor", "TeX tools"):
            s.button(group)
            state = s.post("settings")
            assert state["group"] == group and state["query"] == "appearance"
        assert not toggle(True)["valid"] and copy(s) == "{broken"
        choose(s, "settings.json.reload")
        snapshot = copy(s)
        raw = json.loads(snapshot)
        assert raw["test_future"] == profile["test_future"]
        assert not edit('{"line_wrap":1}')["valid"]
        assert not edit('{"vim_key_bindings":3}')["valid"]
        assert edit(snapshot + "\n  ")["canSave"]
        choose(s, "settings.json.save")
        wait_for("JSON saved", lambda: s.post("settings")["json"]["saved"])
        assert prefs(s)["test_future"] == profile["test_future"]
        s.key("cmd+f")
        s.post("text", "writing_language")
        state = s.post("settings")
        assert state["focus"] == "settings.json.find" and state["json"]["hits"] == 1, state
        capture(s, frames, "json-find")
        s.key("enter")
        s.key("escape")
        s.key("cmd+c")
        assert s.post("clipboard")["clipboard"] == "writing_language"
        assert edit(snapshot + " ")["edited"]
        toggle(False)
        s.button("Editor")
        s.button("Wrap lines")
        wait_for("form change", lambda: not prefs(s)["line_wrap"])
        state = toggle(True)
        assert state["stale"] and not state["canSave"] and copy(s) == snapshot + " "
        s.key("cmd+s")
        assert not prefs(s)["line_wrap"]
        choose(s, "settings.json.reload")
        current = json.loads(copy(s))
        assert not current["line_wrap"]
        current["line_wrap"] = True
        assert edit(json.dumps(current))["canSave"]
        s.key("cmd+s")
        wait_for("keyboard save", lambda: s.post("settings")["json"]["saved"] and prefs(s)["line_wrap"])
        s.post("resize", 360, 280)
        s.key("cmd+f")
        s.key("cmd+a")
        s.post("text", "line_wrap")
        assert s.post("settings")["json"]["hits"] == 1
        capture(s, frames, "json-compact")
        s.key("cmd+w")
        assert s.focused("Json.typ") and owner(s) == original
        s.key("cmd+shift+p")
        s.post("text", "settings.json")
        s.key("enter")
        assert s.post("settings")["json"]["visible"]
        s.key("cmd+w")
        assert owner(s) == original
        print("PASS parked JSON drafts, local validation, Find and Copy, stale form protection, Reload, Save and Cmd+W", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    frames = []
    drafts(opts, frames)
    markers(opts, frames)
    browsing(opts, frames)
    frame_check(opts, frames, "settings-search")
