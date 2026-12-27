"""Drive both language modes with the real app’s private Blood UI windows."""
import argparse
from document import workspace, configure, wait_for

CONFIG = {"tex": {"formatter": "disabled"}, "preview_follow_edits": False}
DOC = "\\documentclass{article}\n\\begin{document}\n"
END = "\n\\end{document}\n"
AMSMATH = "\\usepackage{amsmath}\n"


def check(s, expected):
    actual = s.source()
    assert expected == actual, (expected, actual)


def quick(s, at, key):
    s.select(at)
    s.key("cmd+period")
    wait_for("quick actions", lambda: s.menu_open("TeX Quick Fix"))
    s.key(key)


def typst(opts):
    inline = "= Test\n\nBefore $alpha + x$, after."
    display = inline.replace("$alpha + x$", "$\nalpha + x\n$")
    with workspace("math.typ", inline, opts, profile={"format_after_math_conversion": False}) as s:
        renderer = "Tinymist" if opts.interactive else "PDFium"
        s.renderer(renderer)
        s.select(inline.index("alpha"))
        s.post("context")
        row = s.controls()["context.editor.convert_math"]
        assert row["hint"] == "Convert to display math", row
        s.button(row["name"])
        check(s, display)
        s.renderer(renderer)
        s.select(display.index("alpha"))
        s.trigger("editor.convert_math")
        # Preserve the newline in case it terminates a Typst line comment.
        check(s, inline.replace("x$", "x\n$"))
        s.key("cmd+z")
        check(s, display)
        s.key("cmd+z")
        check(s, inline)
        s.select(3)
        s.post("context")
        assert "context.editor.convert_math" not in s.controls()
        s.key("escape")
        print("PASS Typst menu, two directions, caret eligibility and one-step undo")


def tex(opts):
    inline = DOC + r"Before \((α)\)  , after." + END
    display = inline.replace(r"\((α)\)  ,", r"\[(α),\]")
    with workspace("math.tex", inline, opts, profile=CONFIG) as s:
        s.renderer("PDFium")
        at = inline.index("α")
        s.select(at)
        s.post("context")
        s.button("context.editor.convert_math")
        wait_for("math", lambda: s.menu_open("Convert math"))
        if opts.capture:
            s.snapshot("math choices")
        s.key("1")
        check(s, display)
        quick(s, at, "0")
        wait_for("math", lambda: s.menu_open("Convert math"))
        s.key("1")
        check(s, inline.replace("  ,", ","))
        s.key("cmd+z")
        check(s, display)
        s.key("cmd+z")
        check(s, inline)
        quick(s, at, "0")
        s.key("escape")
        wait_for("back", lambda: s.menu_open("TeX Quick Fix"))
        s.key("escape")
        check(s, inline)
        for n, env in enumerate(("align", "align*", "gather", "gather*", "equation", "equation*"), 2):
            s.select(at)
            s.trigger("editor.convert_math")
            s.key(str(n))
            expected = display.replace(r"\[", r"\begin{" + env + "}").replace(r"\]", r"\end{" + env + "}")
            if env != "equation":
                expected = expected.replace(r"\begin{document}", AMSMATH + r"\begin{document}")
            check(s, expected)
            s.key("cmd+z")
            check(s, inline)
        assert s.path.read_text() == inline
        print("PASS all TeX conversion destinations, automatic packages, punctuation, cancellation and undo")


def notation(opts):
    original = DOC + r"Before \((α)\)  , after. $A \to^{n}_{i} B$" + END
    with workspace("notation.tex", original, opts, profile=CONFIG) as s:
        s.renderer("PDFium")
        at = original.index("α")
        for key, size in enumerate(("auto", "big", "Big", "bigg", "Bigg"), 2):
            quick(s, at, "g")
            wait_for("brackets", lambda: s.menu_open("Convert brackets"))
            if key == 2 and opts.capture:
                s.snapshot("bracket options")
            s.key(str(key))
            left, right = ("left", "right") if size == "auto" else (size, size)
            converted = original.replace("(α)", rf"\{left}(α\{right})")
            check(s, converted)
            assert s.selection() == [converted.index("α"), 0]
            quick(s, converted.index("α"), "g")
            s.key("1")
            check(s, original)
            s.key("cmd+z")
            check(s, converted)
            s.key("cmd+z")
            check(s, original)
        quick(s, original.index(r"\to") + 1, "4")
        wait_for("arrow review", lambda: s.focused("Review changes"))
        s.key("escape")
        check(s, original)
        quick(s, original.index("_{i}"), "4")
        wait_for("arrow review", lambda: s.focused("Review changes"))
        s.key("enter")
        added = original.replace(r"\to^{n}_{i}", r"\xrightarrow[i]{n}").replace(
            r"\begin{document}", AMSMATH + r"\begin{document}")
        check(s, added)
        s.renderer("PDFium")
        quick(s, added.index("rightarrow"), "4")
        s.key("enter")
        check(s, added.replace(r"\xrightarrow[i]{n}", r"\to_{i}^{n}"))
        s.key("cmd+z")
        check(s, added)
        s.key("cmd+z")
        check(s, original)
        assert s.path.read_text() == original
        print("PASS bracket sizes and caret, arrow review and cancellation, amsmath import and undo")


def formatted(opts):
    before = DOC + "\\begin{itemize}\n\\item $x$\n\\end{itemize}" + END
    config = {"tex": {"formatter": "tex-fmt"}, "format_after_math_conversion": True}
    with workspace("converted.tex", before, opts, profile=config) as s:
        s.renderer("PDFium")
        s.select(before.index("$x$") + 1)
        s.trigger("editor.convert_math")
        s.key("1")
        report = s.post("wait", "format")["format"]
        assert report["changed"] and not report["saved"], report
        assert r"\[x\]" in s.source() and "\n  \\item" in s.source()
        assert s.path.read_text() == before
        after = s.source()
        s.key("cmd+z")
        check(s, before)
        s.key("cmd+shift+z")
        check(s, after)
        s.key("cmd+z")
        print("PASS automatic tex-fmt, no save, one undo and redo for both edits")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    typst(options)
    tex(options)
    formatted(options)
    notation(options)
