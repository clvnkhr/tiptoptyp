"""Preview controls belong to one host and fit the PDF at every pane size."""
import argparse
from pathlib import Path
from document import configure, wait_for, workspace
from preview_find import PROFILE, PAPER, matches, page, report, pixels


def edges(c):
    return (c["x"]-c["width"]/2, c["y"]-c["height"]/2,
            c["x"]+c["width"]/2, c["y"]+c["height"]/2)


def contains(outer, inner):
    a, b, c, d = edges(outer)
    x, y, u, v = edges(inner)
    assert x >= a-.1 and y >= b-.1 and u <= c+.1 and v <= d+.1, (outer, inner)


def layout(send):
    controls = send("controls")["controls"]
    names = {c["name"]: c for c in controls}
    pane, bar = names["preview"], names["preview.bar"]
    contains(pane, bar)
    buttons = []
    for c in controls:
        if not c["name"].startswith("preview.") or c["name"] in ("preview.bar", "preview.link"):
            continue
        contains(bar, c)
        if c["name"] != "preview.query":
            buttons.append(c)
    for i, item in enumerate(buttons):
        a, b, c, d = edges(item)
        for other in buttons[:i]:
            x, y, u, v = edges(other)
            assert min(d, v)-max(b, y) < .1 or min(c, u)-max(a, x) < .1, (item, other)
    return names


def gesture(send, name, expected, snap):
    def stop(start, end):
        state = send("ime")
        assert state["enabled"] and state["selection"] == [start, end], state
        return state["x"], state["y"]+state["height"]/2

    send("key", "cmd+left")
    start = stop(0, 0)
    for _ in range(2):
        send("key", "right")
    left = stop(2, 2)
    for _ in range(3):
        send("key", "right")
    right = stop(5, 5)
    assert start[0] < left[0] < right[0]
    send("pointer", "down", *left)
    send("pointer", "move", *right)
    send("pointer", "up", *right)
    stop(2, 5)
    send("preedit", "文字", 3)
    assert send("ime")["composing"]
    current = stop(2, 5)
    assert left[0] < current[0] and send("state")["preview"]["search"]["query"] == expected
    if snap:
        path = Path(send("snapshot")["path"])
        assert path.read_bytes().startswith(b"\x89PNG")
        print("Capture", name, path)
    send("commit", "é")
    assert send("state")["preview"]["search"]["query"] == expected[:2]+"é"+expected[5:]
    send("key", "cmd+z")
    assert send("state")["preview"]["search"]["query"] == expected
    stop(2, 5)


def test(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with workspace("Controls.typ", PAPER, opts, profile=PROFILE) as s:
        s.renderer(renderer)
        s.select(1)
        s.post("focus", "preview")
        s.key("cmd+f")
        s.post("text", "needle")
        matches(s, "needle", 3)
        before = report(s)
        s.button("preview.outline")
        wait_for("outline", lambda: report(s)["search"]["outline"] == 3)
        layout(s.post)
        gesture(s.post, "Preview composition", "needle", opts.capture)
        matches(s, "needle", 3)
        pixels(s, before)
        s.button("preview.page")
        assert s.post("ime")["selection"] == [0, 1]
        s.post("text", "2")
        s.key("enter")
        page(s, 2)
        assert not s.post("ime")["enabled"]
        s.post("appearance", "dark")
        s.button("preview.query")
        if opts.capture:
            s.snapshot("Outline page two")
        print("PASS", renderer, "Preview selection, Japanese preedit, commit and undo, page entry and unchanged rasters")

        s.button("preview.popout")
        def pop(*args):
            return s.post("preview-window", *args)
        page(s, 2, True)
        matches(s, "needle", 3, True)
        gesture(pop, "Detached composition", "needle", opts.capture)
        matches(s, "needle", 3, True)
        for width in [320, 364, 387, 696]:
            pop("resize", width, 270)
            wait_for("detached size", lambda: pop("state")["window"]["size"] == [width, 270])
            layout(pop)
        pop("pointer", "down", *[pop("ime")[key] for key in ("x", "y")])
        pop("preedit", "uncommitted", 3)
        pop("close")
        page(s, 2)
        assert not s.post("ime")["composing"] and s.source() == PAPER
        print("PASS", renderer, "detached IME, independent undo, compact controls, drag cancellation and dock")

        s.post("focus", "source")
        s.post("resize", 640, 400)
        s.key("cmd+alt+f")
        s.trigger("view.problems")
        s.post("focus", "preview")
        s.key("cmd+f")
        compact = layout(s.post)
        assert compact["preview"]["height"] < 60 and "preview.query" in compact
        assert "preview.page" not in compact and "preview.minimize" in compact
        assert edges(compact["preview.bar"])[3] < edges(compact["panel.header"])[1]
        if opts.capture:
            s.snapshot("Short preview above Problems")
        s.key("tab")
        assert "preview.page" in layout(s.post) and s.post("ime")["enabled"]
        s.key("tab")
        assert "preview.query" in layout(s.post)
        for w, h in [(640, 425), (640, 600), (944, 680), (1200, 850), (640, 400)]:
            s.post("resize", w, h)
            layout(s.post)
        s.button("preview.minimize")
        assert "preview.bar" not in s.controls() and s.post("state")["chrome"]["panel"] == "Problems"
        assert s.source() == s.path.read_text() == PAPER
        print("PASS", renderer, "Find and Problems leave 51 points for preview, keyboard field changes, nine panel resizes")


def switch(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    other = "= Second file\n\nOther text.\n"
    for detached in [False, True]:
        with workspace("A.typ", PAPER, opts, profile=PROFILE, files={"B.typ": other}) as s:
            s.renderer(renderer)
            s.trigger("preview.find")
            s.post("text", "needle")
            matches(s, "needle", 3)
            s.post("open", str(s.path.parent / "B.typ"))
            wait_for("new source", lambda: s.focused("B.typ"))
            s.post("focus", "preview.query")
            if detached:
                s.trigger("preview.popout")
            def send(*a):
                return s.post(*(("preview-window", *a) if detached else a))
            page(s, 1, detached)
            pos = send("ime")
            assert pos["enabled"]
            send("pointer", "down", pos["x"], pos["y"])
            send("preedit", "未", 3)
            assert send("ime")["composing"]
            s.trigger("preview.unpin")
            wait_for("new preview", lambda: (p := report(s, detached))["count"] == 1 and p["painted"])
            send("pointer", "up", pos["x"], pos["y"])
            assert not send("ime")["enabled"], send("ime")
            if detached:
                assert send("state")["window"]["responder"] == "preview"
                try:
                    send("text", "lost")
                except RuntimeError as exc:
                    assert "Focus a preview field" in str(exc), exc
                else:
                    raise AssertionError("A hidden preview field still accepted text")
            else:
                s.post("focus", "preview")
            assert not report(s, detached)["search"]["open"]
            send("key", "cmd+f")
            assert send("ime")["selection"] == [0, 0]
            send("text", "Other")
            matches(s, "Other", 1, detached)
            assert s.source() == other
            if detached:
                send("close")
            print("PASS", renderer, "detached" if detached else "inline", "owner change cancels drag, IME and focus before a fresh search")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    test(options)
    switch(options)
