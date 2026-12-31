"""Viewport checks for line diagnostics, nesting and correction in both languages."""

from document import workspace, wait_for
from sticky import units
from window_alignment import pixels
from tex_warnings import options as tex_options

SETTINGS = dict(
    auto_save=False,
    ltex=dict(enabled=False),
    english_grammar=False,
    floating_status_history=False,
    hover_delay_ms=55,
    rainbow_brackets=dict(enabled=False),
)
THEME = ("--ui-theme", "forest-dark")


def frame(s, opts, label):
    shot = s.post("snapshot")
    if opts.capture:
        print("Capture", label, shot["path"], flush=True)
    rgba, w, h, scale = pixels(opts.binary, shot)

    def red(x, y, width, height):
        n = 0
        for v in range(max(0, round(y * scale)), min(h, round((y + height) * scale))):
            for u in range(
                max(0, round(x * scale)), min(w, round((x + width) * scale))
            ):
                at = 4 * (v * w + u)
                r, g, b = rgba[at : at + 3]
                n += abs(r - 220) < 18 and abs(g - 31) < 18 and abs(b - 58) < 18
        return n

    return red


def fault(s, opts, src, token, message):
    def hit():
        return next(
            (
                v
                for k, v in s.controls().items()
                if k.startswith("editor.error.") and message in v["hint"]
            ),
            None,
        )

    wait_for("live end of line error " + message, hit, 20)
    at = units(src[: src.index(token)])
    s.select(at)
    box = hit()
    info = s.post("editor")
    caret = s.post("ime")
    assert info["lineErrors"] and box and caret["enabled"]
    h, cell = info["lineHeight"], info["cellWidth"]
    ink = frame(s, opts, s.path.name + " underline and error")
    # Measure the underline separately from the icon and label. The
    # following text has to stay in its original colour.
    x, y = caret["x"], caret["y"]
    width = len(token) * cell
    assert ink(x + 1, y + h - 2.7, width - 2, 2.6) >= width * 0.65, (token, caret, info)
    assert not ink(x + width + 2, y + h - 2.7, cell - 3, 2.6)
    assert ink(box["x"] - box["width"] / 2, box["y"] - h / 2, box["width"], h) > 50
    s.post("hover", box["x"], box["y"])
    wait_for("full diagnostic from its label", lambda: s.post("tooltip")["card"], 4)
    assert message in s.post("tooltip")["card"]["text"]
    s.key("escape")
    s.button(box["name"])
    assert s.selection() == [at, units(token)], s.selection()
    assert s.source() == src


def overflow(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    with workspace(
        "Long.typ", "Clean", opts, profile=dict(SETTINGS, line_wrap=False), extra=THEME
    ) as s:
        s.renderer(engine)
        s.post("resize", 1350, 820)
        prefix = "#let x = missing  // "
        src = prefix + "notes " * 36 + "\n" + "another line\n" * 70
        s.replace(src)

        def label():
            return next(
                (
                    c
                    for name, c in s.controls().items()
                    if name.startswith("editor.error.")
                    and "unknown variable" in c["hint"]
                ),
                None,
            )

        s.select(50)
        wait_for("unwrapped error", label, 20)
        mark = label()
        editor = s.post("editor")
        left = s.controls()["source"]["x"] - s.controls()["source"]["width"] / 2
        assert mark and mark["x"] + mark["width"] / 2 <= left + editor["gutter"]
        ink = frame(s, opts, "offscreen-message")
        assert ink(mark["x"] - 6, mark["y"] - 8, 12, 16) > 30
        s.post("hover", mark["x"], mark["y"])
        wait_for("gutter hover", lambda: s.post("tooltip")["card"])
        assert "unknown variable" in s.post("tooltip")["card"]["text"]
        s.key("escape")
        s.key("cmd+right")
        assert s.selection() == [src.index("\n"), 0]
        box = label()
        assert box and box["x"] - box["width"] / 2 > s.post("ime")["x"] + 4, box
        if opts.capture:
            s.snapshot("unwrapped-end")
        s.trigger("editor.line_wrap")
        s.select(0)
        n = int(
            (s.controls()["source"]["width"] - editor["gutter"] - 20)
            / editor["cellWidth"]
        )
        s.replace(prefix + "x" * (n - len(prefix) - 1))
        wait_for("last word wrapped beside the message", label, 20)
        s.key("cmd+right")
        box = label()
        caret = s.post("ime")
        assert box and box["x"] - box["width"] / 2 > caret["x"] + 4, (box, caret)
        assert abs(box["y"] - caret["y"] - editor["lineHeight"] / 2) < 0.6
        if opts.capture:
            s.snapshot("wrapped-end")
        s.button(box["name"])
        assert s.selection() == [prefix.index("missing"), len("missing")]
        s.restore()
        print(
            "PASS",
            engine,
            "long error, protected code and caret, hover, pan to message, wrap and action",
        )


def line_errors(opts):
    overflow(opts)
    engine = "Tinymist" if opts.interactive else "PDFium"
    clean = "= A working document\n\nResults\n"
    with workspace("Signals.typ", clean, opts, profile=SETTINGS, extra=THEME) as s:
        s.renderer(engine)
        s.post("resize", 1450, 680)
        src = "== this is atest  $ (\n  (\n  [\n"
        s.replace(src)
        wait_for("Typst compiler location", lambda: s.post("editor")["lineErrors"])
        s.select(0)
        editor = s.post("editor")
        assert not editor["rainbow"]
        targets = [i for i, c in enumerate(src) if c in "$(["]
        assert editor["orphans"] == [dict(start=i, end=i + 1) for i in targets], editor
        start = s.post("ime")
        ink = frame(s, opts, "unclosed Typst heading")
        cell, h = editor["cellWidth"], editor["lineHeight"]
        for pos in targets:
            x = start["x"] + (pos - src.rfind("\n", 0, pos) - 1) * cell
            y = start["y"] + src.count("\n", 0, pos) * h
            assert ink(x, y + 1, cell, h - 4) >= 4, (x, y, editor)
            assert ink(x, y + h - 3, cell, 3) >= 5
        s.replace("#let f = (a, b) => {\n  [Good]\n}\n")
        s.trigger("editor.collapse_all")
        assert "…" in s.post("display")["display"] and not s.post("editor")["orphans"]
        s.trigger("editor.expand_all")
        bad = "= Test\n\n#let x = missing(42)\n"
        s.replace(bad)
        fault(s, opts, bad, "missing", "unknown variable")
        s.replace(clean)
        wait_for(
            "cleared Typst diagnostics", lambda: not s.post("editor")["lineErrors"]
        )
        assert not any(n.startswith("editor.error.") for n in s.controls())
        assert not s.post("editor")["orphans"]
        print(
            "PASS",
            engine,
            "Typst orphan foreground and underline in a heading, folds, error text, hover, jump and repair",
        )
    tex = "\\documentclass{article}\n\\begin{document}\n%s\n\\end{document}\n"
    for compiler in ("pdf-latex", "tectonic"):
        profile = {**tex_options(compiler), **SETTINGS}
        with workspace(
            "Signals.tex", tex % "Clean", opts, profile=profile, extra=THEME
        ) as s:
            s.renderer("PDFium")
            s.post("resize", 1450, 680)
            src = tex % r"Just \badcommand here."
            s.replace(src)
            fault(s, opts, src, r"\badcommand", "Undefined control sequence")
            assert s.post("problems")["compiler"]
            s.replace(tex % r"\( f(x] + y \)")
            seen = s.post("editor")["orphans"]
            assert [s.source()[m["start"] : m["end"]] for m in seen] == ["(", "]"], seen
            s.replace(tex % r"\( f(x) + y \)")
            s.renderer("PDFium")
            wait_for(
                "cleared TeX diagnostics",
                lambda: (
                    not s.post("editor")["lineErrors"]
                    and not s.post("problems")["compiler"]
                ),
            )
            assert not s.post("editor")["orphans"]
            s.restore()
            print(
                "PASS",
                compiler,
                "TeX orphan recovery, precise control sequence, label, hover, activation, log and correction",
            )
