"""Verify sticky context in the actual Blood editor without moving the system pointer."""
import argparse
from document import configure, workspace, wait_for
from window_alignment import pixels, frame_check, PROFILE
from menus import point

HEADINGS = "= Outer\nbody 1\n== Middle\nbody 2\n=== Deep\nbody 3\nbody 4\nbody 5\n== Next\nbody 6\n= Finale\n"
CODE = """= Outer
body 🍎
#let title(
  body,
  fill: rgb("#5077ee"),
) = [
  #text(
    size: 16pt,
    fill: fill,
  )[#body]
  #body
  #body
  #body
  #body
]
= More
"""
TAIL = "body.\n" * 90


def units(s):
    return len(s.encode("utf-16-le")) // 2


def scroll(s, top):
    current = s.post("editor")["scroll"]
    s.post("wheel", 0, top - current)
    state = s.post("editor")
    assert abs(state["scroll"] - top) < .01, (top, state)
    rows = state["stickyRows"]
    assert state["sticky"] == bool(rows)
    boxes = [c for c in s.post("controls")["controls"] if c["name"].startswith("editor.sticky")]
    assert len(boxes) == len(rows)
    src = s.controls()["source"]
    bottom = 0
    for r, b in zip(rows, boxes):
        assert abs(r["clip"]-bottom) < .001
        assert r["height"] > 0 and abs(r["height"]-b["height"]) < .001
        assert abs(b["y"]-b["height"]/2 - (src["y"]-src["height"]/2+r["clip"])) < .001
        bottom = r["clip"]+r["height"]
    return rows


def lines(rows):
    return [r["line"] for r in rows]


def capture(s, frames, label):
    snap = s.post("snapshot")
    frames.append((dict(snap, label=label), s.post("controls")["controls"], ""))
    return snap


def strip(img, box, y, height):
    data, w, _, scale = img
    left = round((box["x"] - box["width"]/2)*scale)
    top = round((box["y"] - box["height"]/2 + y)*scale)
    width = round((box["width"]-12)*scale)
    return b"".join(data[4*(row*w+left):4*(row*w+left+width)] for row in range(top, top+round(height*scale)))


def headings(opts, frames):
    with workspace("Stack.typ", HEADINGS+TAIL, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(len(HEADINGS+TAIL))
        h = s.post("editor")["lineHeight"]
        assert not scroll(s, 0)
        for pos, expected in [(0.5, [1]), (h, [1]), (h+.5, [1, 3]), (2*h, [1, 3]),
                              (2*h+.5, [1, 3, 5]), (4*h, [1, 3, 5])]:
            assert lines(scroll(s, pos)) == expected
        capture(s, frames, "three-levels")
        # The last two levels share an end. Every half-visible portion has
        # its own clipped hitbox, also while scrolling backwards.
        offsets = (0, .5, 3, 8, h-.5, h, h+2, h+8, 2*h-.5, 2*h)
        for delta in offsets + tuple(reversed(offsets)):
            rows = scroll(s, 5*h+delta)
            assert rows[0]["height"] == h and rows[0]["line"] == 1
            assert rows[-1]["clip"]+rows[-1]["height"] == 3*h-delta
            if delta < h:
                assert lines(rows) == [1, 3, 5] and rows[1]["y"] == h-delta
            if delta < 2*h:
                assert rows[-1]["line"] == 5 and rows[-1]["y"] == 2*h-delta
        for delta, label in [(8, "middle-slides"), (h+3, "deep-slides"), (2*h+.5, "next-section")]:
            scroll(s, 5*h+delta)
            capture(s, frames, label)
        assert lines(scroll(s, 7*h+.5)) == [1, 9]
        assert lines(scroll(s, 10*h+.5)) == [11]
        assert lines(scroll(s, 4*h)) == [1, 3, 5]
        point(s, "editor.sticky.3", "down")
        scroll(s, 4*h+1)
        point(s, "editor.sticky.3", "up")
        assert s.selection() == [len(HEADINGS+TAIL), 0]
        point(s, "editor.sticky.3")
        assert s.selection() == [HEADINGS.index("== Middle"), 0]
        assert s.source() == HEADINGS+TAIL
        print("PASS fractional edges, 20 push positions, sibling handoff, wheel cancellation and parent jump", flush=True)


def code(opts, frames):
    src = CODE + TAIL
    config = dict(PROFILE, interface_theme="Dark", sticky_context_rows=True)
    with workspace("Signature.typ", src, opts, profile=config) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(units(src))
        h = s.post("editor")["lineHeight"]
        assert not scroll(s, 0)
        box = s.controls()["source"]
        original = pixels(opts.binary, capture(s, frames, "signature-source"))
        pinned = scroll(s, 3*h)
        assert lines(pinned) == [1, 3, 4, 5, 6, 7]
        stuck = pixels(opts.binary, capture(s, frames, "signature-pinned"))
        for r in pinned:
            part = strip(original, box, (r["line"]-1)*h, h)
            assert len(set(part)) > 10
            assert part == strip(stuck, box, r["y"], h), r
        assert lines(scroll(s, 6*h)) == [1, 3, 4, 5, 6]
        capture(s, frames, "signature-after-call")
        scroll(s, 1.5*h)
        point(s, "editor.sticky.5")
        target = units(src[:src.index("fill: rgb")])
        assert s.selection() == [target, 0]
        state = s.post("editor")
        assert 4*h-state["scroll"] >= sum(r["height"] for r in state["stickyRows"])
        assert s.source() == src
        scroll(s, 3*h)
        s.key("cmd+alt+t")
        wait_for("disabled", lambda: not s.post("editor")["stickyRows"])
        s.trigger("editor.sticky_context")
        wait_for("re-enabled", lambda: lines(s.post("editor")["stickyRows"]) == [1, 3, 4, 5, 6, 7])
        print("PASS six matching Metal rows including gutter and syntax, UTF-16 jump, visible caret, disable and restore", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    group = []
    headings(options, group)
    code(options, group)
    frame_check(options, group, "sticky")
