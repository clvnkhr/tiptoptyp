"""Run the maintained TeX editing fixtures through Blood UI with private input."""
import argparse
import sys
from document import configure, workspace, ROOT, wait_for

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_tex_editor_features import TEX_EDITOR_SOURCE, TEX_ENCLOSING_SOURCE, TYPST_ENCLOSING_SOURCE


def units(s):
    return len(s.encode("utf-16-le")) // 2


def pair(s, source, offset, left, right):
    s.select(units(source[:offset]))
    def span(text, pos):
        return dict(start=units(source[:pos]), end=units(source[:pos + len(text)]))
    expected = dict(left=span(*left), right=span(*right))
    wait_for(f"matching {expected}", lambda: s.post("editor")["pair"] == expected, 4)
    assert s.source() == source


def enclosing(opts):
    src = TEX_ENCLOSING_SOURCE
    with workspace("enclosing.tex", src, opts) as s:
        for word, name in [("β", None), ("α", "align"), ("align", "align"), ("ignored", "quote"), ("More", "quote")]:
            left, right = ("(", ")") if name is None else (f"\\begin{{{name}}}", f"\\end{{{name}}}")
            pair(s, src, src.index(word) + 1, (left, src.index(left)), (right, src.index(right)))
    src = TYPST_ENCLOSING_SOURCE
    with workspace("enclosing.typ", src, opts) as s:
        pair(s, src, src.index("2, 3") + 3, ("(", src.index("(2")), (")", src.index("3)") + 1))
        pair(s, src, src.index("Fake") + 7, ("{", src.index("{")), ("}", src.rindex("}")))
    print("PASS enclosing TeX environments and Typst groups", flush=True)


def editing(opts):
    src = TEX_EDITOR_SOURCE
    with workspace("editing.tex", src, opts) as s:
        s.trigger("build.toggle_automatic_compilation")
        assert s.post("state")["chrome"]["paused"]
        headers = [0, units(src[:src.index("\\newcommand")]), units(src[:src.index("\\begin")])]
        wait_for("TeX fold arrows", lambda: s.post("editor")["headers"] == headers)
        state = s.post("editor")
        assert state["language"] == "LaTeX" and state["rainbow"] and state["guides"]
        s.select(0)
        rev = s.post("source")["revision"]
        for _ in range(3):
            s.key("cmd+alt+l")
            assert s.post("display")["display"] == "\\section{Editor parity}…\n"
            assert s.post("source")["revision"] == rev
            s.key("cmd+alt+l")
            assert s.post("display")["display"] == src
        s.trigger("editor.collapse_all")
        assert len(s.post("editor")["folds"]) == 1
        s.trigger("editor.expand_all")
        assert s.post("display")["display"] == src
        wait_for("gutter fold controls", lambda: "gutter.fold" in s.controls())
        s.button("gutter.fold")
        assert "…" in s.post("display")["display"]
        s.trigger("editor.expand_all")
        s.select(units(src[:src.index("example")]))
        s.post("context")
        assert "context.open" in s.controls()
        if opts.capture:
            s.snapshot("TeX menu")
        s.key("escape")
        assert "context.open" not in s.controls()
        s.key("shift+f10")
        s.button("context.copy")
        assert s.post("clipboard")["clipboard"] == "https://example.test/tex-parity"
        assert s.source() == src
        s.select(units(src))
        s.post("text", "{")
        paired = src + "{}"
        pair(s, paired, len(src)+1, ("{", len(src)), ("}", len(src)+1))
        if opts.capture:
            s.snapshot("TeX pairs")
        rev = s.post("source")["revision"]
        s.post("text", "}")
        assert s.post("source")["revision"] == rev and s.selection() == [units(src)+2, 0]
        s.key("left")
        s.key("backspace")
        assert s.source() == src
        s.key("cmd+z")
        assert s.source() == paired
        s.key("cmd+shift+z")
        assert s.source() == src
        for _ in range(2):
            s.post("text", "$")
        assert s.source() == src + "$$$$" and s.selection() == [units(src)+2, 0]
        s.key("cmd+z")
        assert s.source() == src
        s.key("cmd+shift+z")
        assert s.source() == src + "$$$$" and s.selection() == [units(src)+2, 0]
        s.key("cmd+z")
        assert s.source() == src
        print("PASS tex_editing folds, gutter, menu, paired typing, undo, redo", flush=True)

        for op, end in [("(", ")"), ("[", "]")]:
            text = src + "\\" + op + "\\" + end
            start = units(src) + 2
            def create():
                s.replace(src)
                s.key("cmd+down")
                s.post("text", "\\")
                s.post("text", op)
                assert s.source() == text and s.selection() == [start, 0]
                return s.post("source")["revision"]
            rev = create()
            s.post("text", "\\")
            assert s.post("source")["revision"] == rev and s.selection() == [start+1, 0]
            s.post("text", "a")
            s.post("text", "lpha")
            full = src + "\\" + op + "\\alpha\\" + end
            assert s.source() == full
            rev = s.post("source")["revision"]
            for ch in ("\\", end):
                s.post("text", ch)
                assert s.post("source")["revision"] == rev
            assert s.selection() == [units(full), 0]
            rev = create()
            s.post("text", "\\")
            s.key("backspace")
            assert s.post("source")["revision"] == rev and s.selection() == [start, 0]
            s.post("text", end)
            assert s.selection() == [start+2, 0] and s.post("source")["revision"] == rev
            for cancel in ("arrows", "select", "paste", "tabs"):
                create()
                s.post("text", "\\")
                if cancel == "arrows":
                    s.key("left")
                    s.key("right")
                elif cancel == "select":
                    s.select(start+1)
                elif cancel == "tabs":
                    s.key("cmd+n")
                    s.key("cmd+w")
                s.post("paste" if cancel == "paste" else "text", "a")
                assert s.source() == src + "\\" + op + "\\a" + end, cancel
        for env, base, space in [("align", "", "  "), ("aligned", "  ", "  "), ("document", "", ""), ("verbatim", "", "  ")]:
            before = src + base + f"\\begin{{{env}}}"
            s.replace(before)
            s.key("enter")
            assert s.source() == before + "\n" + base + space + "\n" + base + f"\\end{{{env}}}"
            s.key("cmd+z")
            assert s.source() == before
        s.restore()
        print("PASS tex_backslash_closers, command continuation, cancellation and indentation", flush=True)

        s.select(units(src))
        rev = s.post("source")["revision"]
        before = s.post("ime")
        assert before["enabled"] and not before["composing"]
        s.post("preedit", "にほん", 3)
        after = s.post("ime")
        assert after["composing"] and after["x"] > before["x"]
        assert s.post("source")["revision"] == rev
        if opts.capture:
            s.snapshot("TeX composition")
        s.post("commit", "日本🍎")
        assert s.source() == src + "日本🍎" and not s.post("ime")["composing"]
        assert s.selection() == [units(src)+4, 0]
        s.key("cmd+z")
        assert s.source() == src and s.path.read_text() == src
        print("PASS marked text, commit and Undo", flush=True)


def sticky(opts):
    src = "\\documentclass{article}\n\\begin{document}\n\\section{Title}\n" + "Short line.\n" * 90 + "\\end{document}\n"
    with workspace("sticky.tex", src, opts) as s:
        s.renderer("PDFium")
        s.post("wheel", 0, 320)
        wait_for("sticky TeX title", lambda: "editor.sticky" in s.controls())
        s.key("cmd+alt+t")
        wait_for("hide sticky control", lambda: "editor.sticky" not in s.controls(), 4)
        s.trigger("editor.sticky_context")
        wait_for("restore sticky control", lambda: "editor.sticky" in s.controls(), 4)
        s.button("editor.sticky")
        assert s.selection() == [src.index("\\section"), 0]
        assert s.source() == src
        print("PASS sticky context, jump and restore", flush=True)


def selection(opts):
    prefix = "= 🦆 First\n" + "猫 🦆 é.\n" * 90
    body = "= Second\n" + "A line with αβ 🦆.\n" * 160
    src = prefix + body
    profile = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}
    with workspace("Selection.typ", src, opts, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("resize", 980, 650)
        for folded in (False, True):
            s.select(0)
            if folded:
                s.trigger("editor.toggle_fold")
            shown = s.post("display")["display"]
            assert ("…" in shown) == folded and shown.endswith(body)
            start = units(shown[:shown.index("A line")])
            s.select(start)
            s.trigger("editor.toggle_vim_mode")
            for key, delta in (("l", 1), ("h", 0), ("w", 2), ("b", 0)):
                s.post("text", key)
                assert s.selection() == [start + delta, 0], (folded, key, s.selection())
            s.key("ctrl+d")
            advanced, length = s.selection()
            line = units("A line with αβ 🦆.\n")
            assert advanced > start and length == 0 and (advanced - start) % line == 0
            s.key("ctrl+u")
            assert s.selection()[0] < advanced
            s.trigger("editor.toggle_vim_mode")
            s.select(start + 99 * line, line)
            assert s.selection() == [start + 99 * line, line]
            assert s.source() == src
        s.trigger("editor.expand_all")
        assert s.selection() == [units(prefix + "= Second\n") + 99 * line, line]
        print("PASS UTF-16 and Vim movements across folded and expanded Unicode text", flush=True)


if __name__ == "__main__":
    methods = dict(editing=editing, enclosing=enclosing, sticky=sticky, selection=selection)
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", action="append", choices=methods)
    args = configure(ap)
    for name in args.only or methods:
        methods[name](args)
