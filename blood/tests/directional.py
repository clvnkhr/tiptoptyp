"""Check mixed-direction carets, actual highlighted pixels and transient input."""
import argparse
from document import configure, wait_for, workspace
from sticky import units
from window_alignment import PROFILE, pixels

ROWS = ["abc אבג xyz", "שלום עולם", "مرحباً Hello 17", "a אבג 123 דהו !", "Wiiii The end",
        "אבג  ", "\tאבג", "a 🍎 אבג end"]
SRC = "\n\n".join(ROWS) + "\n"


def stop(s):
    c = s.post("ime")
    assert c["enabled"]
    return c["x"], c["y"] + c["height"]/2


def capture(s, opts, name):
    shot = s.post("snapshot")
    if opts.capture:
        print("Capture", name, shot["path"], flush=True)
    return pixels(opts.binary, shot)


def bands(s, opts, x, y, label):
    # Take the same horizontal slice with and without selection. The
    # middle gap is gimel, which is outside the first two Hebrew letters.
    normal = capture(s, opts, label+" baseline")
    if label == "source":
        s.select(1, 5)
    else:
        s.post("pointer", "down", x[1], y)
        s.post("pointer", "move", x[6], y)
        s.post("pointer", "up", x[6], y)
    assert s.post("ime")["selection"] == [1, 6], s.post("ime")
    marked = capture(s, opts, label+" selection")
    assert normal[1:] == marked[1:]
    _, w, _, scale = normal

    def changed(i, j):
        # Both snapshots use exactly the same foreground glyphs.
        pt = round((x[i]+x[j])*.5*scale)
        total = 0
        for row in range(round((y-6)*scale), round((y+6)*scale)):
            a = (row*w+pt)*4
            total += normal[0][a:a+4] != marked[0][a:a+4]
        return total

    delta = changed(1, 4), changed(4, 6), changed(6, 7)
    assert delta[0] >= 4 and delta[1] <= 1 and delta[2] >= 4, (label, x, delta)


def check(opts, family):
    engine = "Tinymist" if opts.interactive else "PDFium"
    p = dict(PROFILE, auto_save=False, english_grammar=False,
             interface_theme="Dark" if opts.interactive else "Light")
    if family:
        p["code_font_family"] = family
    with workspace("Directions.typ", SRC, opts, profile=p, files={"Other.typ": "Fresh\n"}) as s:
        s.renderer(engine)
        assert s.post("editor")["proportional"] == bool(family)
        start = checked = 0
        for idx, row in enumerate(ROWS):
            xs = []
            for col in range(len(row)+1):
                # The tanwin extends the preceding Arabic grapheme.
                if idx == 2 and col == 5:
                    continue
                pos = start + units(row[:col])
                s.select(pos)
                x, y = stop(s)
                s.post("click", x, y)
                assert s.selection() == [pos, 0], (row, col, x, s.selection())
                xs.append(x)
                checked += 1
            if idx == 0:
                assert xs[4] < xs[6] < xs[5] < xs[7], xs
                s.select(1)
                bands(s, opts, xs, y, "source")
            if idx == 1:
                assert all(a > b for a, b in zip(xs, xs[1:])), xs
            if idx == 2:
                # The Typst number uses a different color. Its stops must
                # still be within the Latin run, before the Arabic word.
                assert xs[-2] < xs[3], xs
            if idx == 3:
                assert xs[7] < xs[3], xs
            if idx == 5:
                assert all(a > b for a, b in zip(xs, xs[1:])), xs
            start += units(row) + 2
        print("PASS", engine, family or "fixed", checked, "logical positions, Hebrew, Arabic, numbers and source selection")

        pos = SRC.index("The end")
        rev = s.post("source")["revision"]
        s.select(pos, 3)
        xs = []
        for at in (0, 2, 4, 6):
            s.post("preedit", "אבג", at)
            c = s.post("ime")
            assert c["composing"] and c["selection"] == [pos, pos+3]
            xs.append(c["x"])
        assert all(a > b for a, b in zip(xs, xs[1:])), xs
        assert s.post("source")["revision"] == rev and s.source() == SRC
        s.post("resize", 790, 560)
        assert s.post("ime")["composing"]
        if opts.capture:
            s.snapshot("Reverse composition")
        s.post("commit", "אבג")
        assert s.source() == SRC.replace("The", "אבג") and not s.post("ime")["composing"]
        s.key("cmd+z")
        assert s.source() == SRC
        s.select(0)
        first = stop(s)
        s.select(pos)
        s.post("preedit", "日本", 3)
        s.post("click", *first)
        assert not s.post("ime")["composing"] and s.selection() == [0, 0]
        s.post("preedit", "日本", 3)
        s.key("escape")
        assert not s.post("ime")["composing"] and s.source() == SRC
        s.post("preedit", "日本", 3)
        s.key("cmd+f")
        assert not s.post("ime")["composing"]
        print("PASS", engine, family or "fixed", "inline replacement, IME bounds on resize, undo and cancellation")

        s.post("text", ROWS[0])
        s.key("cmd+left")
        xs = []
        for i in range(len(ROWS[0])+1):
            if i:
                s.key("right")
            x, y = stop(s)
            xs.append(x)
        assert xs[4] < xs[6] < xs[5] < xs[7]
        s.key("cmd+left")
        bands(s, opts, xs, y, "find")
        s.post("commit", "文")
        assert s.post("find")["find"]["query"] == "a文ג xyz"
        s.key("escape")
        s.select(0)
        s.post("preedit", "文字", 3)
        assert s.post("ime")["composing"]
        s.post("open", str(s.path.parent / "Other.typ"))
        wait_for("different document", lambda: s.focused("Other.typ"))
        assert not s.post("ime")["composing"] and s.source() == "Fresh\n" and s.path.read_text() == SRC
        print("PASS", engine, family or "fixed", "Find selection pixels, replacement and leaving a composing document")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    for font in (None, "Georgia"):
        check(options, font)
