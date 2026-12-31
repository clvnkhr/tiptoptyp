"""Drive pane changes and look for the painted caret, not just the clamped IME box."""

import argparse

from document import configure, workspace
from line_errors import SETTINGS, THEME
from window_alignment import pixels


def caret(s, opts, tag):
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
            # Forest Dark uses #a5d6a7 for the insertion point.
            if all(abs(a - b) < 5 for a, b in zip(buf[at : at + 3], (165, 214, 167))):
                hits += 1
                break
    assert hits > k * cursor["height"] * 0.6, (
        tag,
        cursor,
        hits,
        s.post("editor")["scroll"],
    )
    return cursor["x"], cursor["y"]


def check(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    first = "a long paragraph for wrapping " * 10
    text = first + "\n" + "Next line\n" * 120
    for wrap in (False, True):
        with workspace(
            "Resize.typ",
            text,
            opts,
            profile=dict(SETTINGS, line_wrap=wrap),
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
