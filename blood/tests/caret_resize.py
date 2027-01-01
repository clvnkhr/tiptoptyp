"""Drive pane changes and look for the painted caret, not just the clamped IME box."""

import argparse
import time

from document import configure, wait_for, workspace
from line_errors import SETTINGS, THEME
from settings_search import prefs, search
from window_alignment import pixels


# Forest Dark uses the caret color in source and the accent in text fields.
SOURCE_INK = bytes.fromhex("a5d6a7")
FIELD_INK = bytes.fromhex("72b37e")


def caret_pixels(s, opts, tag, ink=SOURCE_INK):
    cursor = s.post("ime")
    assert cursor["enabled"]
    viewport = s.post("snapshot")
    buf, width, _, k = pixels(opts.binary, viewport)
    if opts.capture:
        print("Capture", tag, viewport["path"], flush=True)
    x, y = round(k * cursor["x"]), round(k * cursor["y"])
    hits = 0
    for yy in range(y, y + round(k * cursor["height"])):
        for xx in range(x - 1, x + round(k * 2) + 1):
            at = 4 * (yy * width + xx)
            if all(abs(a - b) < 5 for a, b in zip(buf[at : at + 3], ink)):
                hits += 1
                break
    return cursor, hits, k


def caret(s, opts, tag):
    cursor, hits, k = caret_pixels(s, opts, tag)
    assert hits > k * cursor["height"] * 0.6, (
        tag,
        cursor,
        hits,
        s.post("editor")["scroll"],
    )
    return cursor["x"], cursor["y"]


def field_blink(s, opts, name):
    before = s.post("ime")
    assert before["selection"][0] == before["selection"][1]

    def visible():
        cursor, hits, scale = caret_pixels(s, opts, name, FIELD_INK)
        assert cursor == before
        return hits > scale * cursor["height"] * 0.6

    assert visible()
    wait_for(name + " turns off", lambda: not visible(), 3)
    wait_for(name + " turns on", visible, 3)


def blink(opts, engine):
    text = "= Caret\n\nKeep this line still.\n\n"
    profile = dict(SETTINGS, editor_effects={"enabled": False})
    with workspace("Blink.typ", text, opts, profile=profile, extra=THEME) as s:
        s.renderer(engine)
        s.post("resize", 930, 540)
        at = text.index("still.") + 6
        s.select(at)
        assert "blink_caret" not in prefs(s)
        start = caret(s, opts, "blink-on")

        def dark():
            cursor, hits, _ = caret_pixels(s, opts, "blink-sample")
            assert (cursor["x"], cursor["y"]) == start
            return not hits

        wait_for("caret turns off", dark, 3)
        wait_for("caret turns on", lambda: not dark(), 3)
        wait_for("next dark phase", dark, 3)
        s.post("commit", "x")
        assert caret(s, opts, "blink-on-edit")[0] > start[0]
        assert s.source() == text[:at] + "x" + text[at:]
        s.key("cmd+z")
        assert s.source() == text
        s.select(at)
        wait_for("blink resumes after undo", dark, 3)
        s.key("left")
        assert caret(s, opts, "blink-on-move")[0] < start[0]
        s.post("window", "deactivate")
        assert not s.post("ime")["enabled"]
        s.post("window", "activate")
        caret(s, opts, "blink-on-activation")

        s.key("cmd+f")
        s.post("text", "absent")
        field_blink(s, opts, "blink-find")
        s.key("escape")
        for enabled in (False, True):
            s.key("cmd+,")
            assert search(s, "cursor blink")["selectedKey"] == "blink_caret"
            if not enabled:
                field_blink(s, opts, "blink-settings")
            s.key("enter")
            assert s.post("settings")["focus"] == "settings.blink_caret"
            if opts.capture:
                s.snapshot("blink-setting")
            s.key("space")
            wait_for("caret preference", lambda: prefs(s).get("blink_caret") is enabled)
            s.key("cmd+w")
            wait_for("editor active", lambda: s.focused("Blink.typ"))
            s.select(at)
            if enabled:
                wait_for("blink reenabled", dark, 3)
            else:
                time.sleep(0.63)
                assert caret(s, opts, "blink-disabled") == start
        assert s.path.read_text() == s.source() == text and s.selection() == [at, 0]
        print("PASS", engine, "blink, edit, undo, navigation, focus, Find, Settings, disable and reenable")


def check(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    blink(opts, engine)
    first = "a long paragraph for wrapping " * 10
    text = first + "\n" + "Next line\n" * 120
    for wrap in (False, True):
        with workspace(
            "Resize.typ",
            text,
            opts,
            profile=dict(SETTINGS, line_wrap=wrap, blink_caret=False),
            extra=THEME,
            files={"Paper.tex": r"\relax"},
        ) as s:
            s.renderer(engine)
            s.post("resize", 1350, 820)
            h = s.post("editor")["lineHeight"]
            offset = 38 if not wrap else 21
            at = len(first) + 1 + offset * 10
            s.select(at)
            start = caret(s, opts, "tall")
            for i in range(2):
                s.post("resize", 1350, 413)
                short = caret(s, opts, "short")
                assert short[1] < start[1] and s.post("editor")["scroll"] > 0
                s.post("resize", 1350, 820)
                assert caret(s, opts, "restored") == start
                assert s.selection() == [at, 0]
            if wrap:
                hdl = s.controls()["split.preview"]
                x, y = hdl["x"], hdl["y"]
                s.post("pointer", "down", x, y)
                for dx in (-65, -150, -202, -120, 0):
                    s.post("pointer", "move", x + dx, y)
                    assert abs(caret(s, opts, "divider")[1] - start[1]) < 1
                s.post("pointer", "up", x, y)
                s.post("focus", "source")
                s.post("wheel", 0, 60 * h)
                scroll = s.post("editor")["scroll"]
                assert scroll > 45 * h
                s.post("resize", 1350, 650)
                assert s.post("editor")["scroll"] == scroll
            else:
                s.select(50)
                pos = caret(s, opts, "wide")
                s.post("resize", 820, 820)
                assert caret(s, opts, "narrow")[0] < pos[0]
                assert s.post("editor")["pan"] > 0
                s.post("resize", 1350, 820)
                assert (
                    caret(s, opts, "wide-again") == pos and s.post("editor")["pan"] == 0
                )
            assert s.source() == text
            print(
                "PASS",
                engine,
                "caret pixels, pane bounds and selection during resize, wrap",
                wrap,
                flush=True,
            )


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
