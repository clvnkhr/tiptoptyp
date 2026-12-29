"""Exercise replacement drafts separately from the source selection and match ranges."""
import argparse
from document import configure, workspace, wait_for

SOURCE = "one 🚲 one and one\n"


def exercise(opts):
    with workspace("Matches.typ", SOURCE, opts, profile={"auto_save": False},
                   files={"Other.typ": "one apple\n"}) as s:
        engine = "Tinymist" if opts.interactive else "PDFium"
        s.renderer(engine)

        def check(n, count, selection, draft):
            def ready():
                panel = s.post("find")["find"]
                return panel["visible"] and panel["replace"] and panel["summary"] == f"{n} / {count}" and panel["replacement"] == draft
            wait_for("match count and draft", ready)
            assert s.selection() == selection, s.selection()

        s.key("cmd+alt+f")
        s.post("text", "one")
        check(1, 3, [0, 3], "")
        s.key("tab")
        s.post("text", "two")
        check(1, 3, [0, 3], "two")
        s.button("edit.find_next")
        check(2, 3, [7, 3], "two")
        if opts.capture:
            s.snapshot("Second of three")
        s.button("edit.replace_one")
        assert s.source() == "one 🚲 two and one\n"
        check(2, 2, [15, 3], "two")
        s.button("edit.find_previous")
        check(1, 2, [0, 3], "two")
        s.button("find.replacement")
        s.key("cmd+a")
        s.key("backspace")
        check(1, 2, [0, 3], "")
        s.button("edit.find_previous")
        check(2, 2, [15, 3], "")
        s.button("edit.replace_all")
        assert s.source() == " 🚲 two and \n"
        s.key("escape")
        s.key("cmd+z")
        assert s.source() == "one 🚲 two and one\n"
        s.key("cmd+z")
        assert s.source() == SOURCE
        print("PASS", engine, "replacement drafts, UTF-16 selection, next, previous, deletion and two independent undos")
        s.select(0)
        s.key("cmd+alt+f")
        s.key("cmd+a")
        s.post("text", r"(on)e")
        s.button("edit.find_regex")
        s.button("find.replacement")
        s.post("text", "$1ly")
        s.button("edit.find_next")
        check(2, 3, [7, 3], "$1ly")
        s.button("edit.replace_one")
        assert s.source() == "one 🚲 only and one\n", s.source()
        s.post("open", str(s.path.with_name("Other.typ")))
        wait_for("other file", lambda: s.focused("Other.typ"))
        s.button("edit.find_next")
        check(1, 1, [0, 3], "$1ly")
        s.button("edit.replace_one")
        assert s.source() == "only apple\n"
        s.key("escape")
        s.key("cmd+z")
        s.key("ctrl+shift+tab")
        wait_for("original file", lambda: s.focused("Matches.typ"))
        assert s.source() == "one 🚲 only and one\n"
        s.key("cmd+z")
        assert s.source() == SOURCE == s.path.read_text()
        print("PASS", engine, "regex expansion, workspace tab ownership and undo")


def field_history(opts):
    text = "red one two\n"
    engine = "Tinymist" if opts.interactive else "PDFium"
    with workspace("Fields.typ", text, opts, profile={"auto_save": False}) as s:
        s.renderer(engine)
        s.post("text", "x")
        changed = "x" + text

        def assert_panel(query, replacement=""):
            view = s.post("find")["find"]
            assert view["visible"] and view["query"] == query and view["replacement"] == replacement, view
            assert s.source() == changed

        s.key("cmd+alt+f")
        s.key("cmd+z")
        assert_panel("")
        s.post("text", "one two")
        s.key("alt+left")
        s.post("text", "red ")
        assert_panel("one red two")
        s.key("cmd+z")
        assert_panel("one two")
        s.key("cmd+shift+z")
        assert_panel("one red two")
        s.key("alt+backspace")
        assert_panel("one two")
        s.key("alt+shift+right")
        s.key("cmd+x")
        assert_panel("one ")
        assert s.post("clipboard")["clipboard"] == "two"
        s.trigger("edit.undo")
        assert_panel("one two")
        s.trigger("edit.redo")
        assert_panel("one ")
        s.key("cmd+z")
        s.key("tab")
        s.post("paste", "new 🚲\n\tline")
        assert_panel("one two", "new 🚲\n\tline")
        s.key("cmd+z")
        s.key("cmd+z")
        assert_panel("one two")
        s.key("cmd+shift+z")
        assert_panel("one two", "new 🚲\n\tline")
        s.key("cmd+a")
        s.post("text", "two")
        s.key("tab")
        s.key("ctrl+a")
        s.key("ctrl+d")
        assert_panel("ne two", "two")
        s.key("cmd+z")
        assert_panel("one two", "two")
        if opts.capture:
            s.snapshot("Local field history")
        s.key("escape")
        assert s.source() == changed
        print("PASS", engine, "Find and Replace isolate undo, redo, cut, Option, Control and multiline paste")

        s.key("cmd+shift+p")
        wait_for("Commands", lambda: s.menu_open("Commands"))
        s.post("text", "format document")
        m = s.post("menu")["menu"]
        s.key("alt+backspace")
        assert s.post("menu")["menu"]["query"] == "format "
        s.key("cmd+z")
        assert s.post("menu")["menu"]["query"] == "format document"
        s.trigger("edit.redo")
        menu = s.post("menu")["menu"]
        assert menu["ticket"] == m["ticket"] and menu["query"] == "format "
        s.key("escape")
        assert s.source() == changed
        s.key("cmd+z")
        assert s.source() == text == s.path.read_text()
        print("PASS", engine, "palette query history, stable menu ownership and return to document undo")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    field_history(options)
    exercise(options)
