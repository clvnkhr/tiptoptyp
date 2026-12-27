"""Measured, cursor-free zoom and divider journeys on real preview surfaces."""
import argparse
import time

from document import configure, workspace, wait_for

PROFILE = {"ltex": {"enabled": False}, "tex": {"compiler": "Tectonic"}}
TALL = (r"\documentclass{article}" "\n"
        r"\usepackage[paperwidth=400pt,paperheight=1600pt,margin=24pt]{geometry}" "\n"
        r"\begin{document}" "\n" + "\n\\newpage\n".join(
            r"\section*{Resize page " + str(i) + "}\n" +
            "".join("PDFium resident row " + str(j) + r". \(\int_0^1 x^2\,dx = 1/3\).\par" "\n"
                    for j in range(12)) for i in range(1, 4)) + "\n\\end{document}\n")


def fractional():
    return "\n#pagebreak()\n".join(
        f"#set page(width: {548.3 + 7.15*(i%6):.2f}pt, height: {1620.15 + i%5*59.33:.2f}pt, margin: 42pt)\n"
        f"= Page {i}\n\n" + "\n".join(f"Row {j} $integral_0^1 x^2 dif x = 1/3$ \\" for j in range(18))
        for i in range(1, 49)) + "\n"


def settled(s, page=None, detached=False):
    def probe():
        g = s.post("preview-window", "geometry") if detached else s.post("geometry")
        return g["ready"] and g["presented"] and not g["settling"] and not g["requests_pending"] and (
            page is None or g["page"] == page)
    wait_for(f"current view of page {page}", probe, 20)
    return s.post("preview-window", "geometry") if detached else s.post("geometry")


def point(g, x, y):
    frame = next(f for f in g["pages"] if f["y"] <= y <= f["y"] + f["h"])
    return frame["page"], (x - frame["x"]) / g["scale"], (y - frame["y"]) / g["scale"]


def assert_position(g, saved, x, y, vertical=False):
    frame = next(f for f in g["pages"] if f["page"] == saved[0])
    dx = frame["x"] + saved[1] * g["scale"] - x
    dy = frame["y"] + saved[2] * g["scale"] - y
    assert abs(dy) <= 1.1 and (vertical or abs(dx) <= 1.1), (dx, dy, saved, g)
    return max(abs(dy), 0 if vertical else abs(dx))


def resize(s, n, shifts, opts):
    worst = 0.0
    before = settled(s, n)
    saved = point(before, 30, 0)
    for turn, shift in enumerate(shifts):
        h = s.controls()["split.preview"]
        x, y = h["x"], h["y"]
        s.post("pointer", "down", x, y)
        for i in range(1, 7):
            end = x + shift * i / 6
            s.post("pointer", "move", end, y)
            if i == 3:
                time.sleep(.18)
                if opts.capture and turn == 0:
                    s.snapshot("divider-held")
            g = s.post("geometry")
            assert g["held"] and g["presented"] and g["page"] == n, g
            assert g["requests"] == before["requests"] and g["admissions"] == before["admissions"], (before, g)
            worst = max(worst, assert_position(g, saved, 30, 0, vertical=True))
            assert abs(s.controls()["split.preview"]["x"] - end) <= 2
        assert g["feedback"] > before["feedback"]
        s.post("pointer", "up", end, y)
        after = settled(s, n)
        assert not after["held"] and after["scale"] != before["scale"]
        added = after["requests"] - before["requests"]
        assert added == after["admissions"] - before["admissions"]
        assert added == 1 if not opts.interactive else 0 <= added <= 1, (before, after)
        worst = max(worst, assert_position(after, saved, 30, 0, vertical=True))
        before = after
    print(f"PASS {len(shifts)} held divider drags, stable counters, final sharp image, max top drift {worst:.3f} pt", flush=True)


def zoom(s, n):
    before = settled(s, n)
    b = s.controls()["preview"]
    local = (b["width"]*.71, b["height"]*.39)
    x = b["x"] - b["width"]/2 + local[0]
    y = b["y"] - b["height"]/2 + local[1]
    saved = point(before, *local)
    worst = 0.0
    for modifier in ("cmd", "ctrl"):
        for step in (-27, 27):
            s.post("wheel", 0, step, x, y, modifier)
            g = settled(s, n)
            assert (step < 0) == (g["scale"] > before["scale"])
            worst = max(worst, assert_position(g, saved, *local))
            before = g
    print(f"PASS Cmd and Ctrl wheel at off-center pointer, max drift {worst:.3f} pt", flush=True)


def keyboard(opts):
    with workspace("zoom-cache.typ", fractional(), opts, profile=PROFILE) as s:
        s.renderer("Tinymist")
        s.button("preview")
        first = settled(s, 1)
        assert first["cache"] and first["cached"] == 1
        for i in range(4):
            s.key("cmd+alt+plus")
            g = s.post("geometry")
            assert g["presented"] and g["settling"] and g["requests"] == first["requests"], g
            assert g["feedback"] > first["feedback"] + i
        end = settled(s, 1)
        assert end["zoom"] > 1.7 and end["cached"] == 2
        assert end["admissions"] == first["admissions"] + 1
        assert end["requests"] == first["requests"] + 1
        s.key("cmd+alt+0")
        fit = settled(s, 1)
        assert fit["zoom"] == 1 and fit["requests"] == end["requests"]
        for enabled in (False, True):
            s.key("cmd+,")
            s.post("text", "preview_zoom_snapshot")
            s.key("enter")
            s.key("cmd+w")
            wait_for("snapshot setting", lambda: s.post("geometry")["cache"] is enabled)
            assert settled(s, 1)["cached"] == 1
            s.post("focus", "preview")
            s.key("cmd+alt+=")
            assert s.post("geometry")["settling"] is enabled
            assert settled(s, 1)["cached"] == (2 if enabled else 1)
            s.key("cmd+alt+0")
            assert settled(s, 1)["zoom"] == 1
        dark = s.post("state")["pageDark"]
        for expected in (not dark, dark):
            s.post("text", "t")
            wait_for("temporary inversion", lambda: s.post("state")["pageDark"] is expected)
            settled(s, 1)
        s.key("escape")
        assert s.post("state")["pane"] == "source"
        assert s.source() == fractional()
        print("PASS keyboard zoom burst, single admission, instant fit, snapshot setting and temporary inversion", flush=True)


def run(opts, full=False):
    name = "full-resize.typ" if full else "partial-resize.typ" if opts.interactive else "resize-tall.tex"
    pages = 48 if opts.interactive else 3
    source = fractional() if opts.interactive else TALL
    with workspace(name, source, opts, profile=PROFILE, extra=("--interactive",) if full else ()) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.trigger("tabs.use_for_preview")
        s.post("focus", "preview")
        s.key("home")
        g = settled(s, 1)
        s.post("wheel", 0, -149)
        assert settled(s, 1)["requests"] == g["requests"]
        s.key("end")
        settled(s, pages)
        s.post("wheel", 0, 95)
        settled(s, pages)
        resize(s, pages, [220, -220]*3 if opts.interactive else [96, -96]*2, opts)
        zoom(s, pages)
        if opts.capture:
            s.snapshot("zoom-release")
        assert s.source() == source and s.path.read_text() == source
        s.key("escape")
        assert s.post("state")["pane"] == "source"
        s.post("focus", "preview")
        s.key("cmd+2")
        assert s.post("state")["pane"] == "source"
        s.key("cmd+3")
        settled(s, pages)
        print("PASS clamped wheel, Home, End, Escape, hide and restore, unchanged source", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    run(options)
    if options.interactive:
        run(options, True)
        keyboard(options)
