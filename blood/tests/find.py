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


def field_pointer(opts):
    text = "= Language\n\nA quick word here.\n\nA Quick word there.\n"
    engine = "Tinymist" if opts.interactive else "PDFium"
    with workspace("Find.typ", text, opts, files={"Other.typ": "quick word\n"},
                   profile={"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}) as s:
        s.renderer(engine)

        def find():
            return s.post("find")["find"]

        def position(start, end):
            ime = s.post("ime")
            assert ime["enabled"] and ime["selection"] == [start, end], ime
            return ime["x"], ime["y"]+ime["height"]*0.5

        def check_layout():
            controls = s.controls()
            def box(name):
                b = controls[name]
                return b["x"]-b["width"]/2, b["x"]+b["width"]/2
            assert box("find.toggle")[1] < box("find.query")[0]
            assert box("find.query")[1] < box("edit.find_previous")[0] < box("edit.find_next")[0] < box("find.close")[0]
            assert box("edit.find_case")[1] <= box("edit.find_regex")[0]
            if "find.message" in controls:
                assert box("find.message")[1] <= box("edit.find_case")[0]
            if "find.replacement" in controls:
                assert box("find.replacement")[1] < box("edit.replace_one")[0] < box("edit.replace_all")[0]
            return controls

        s.key("cmd+f")
        s.post("text", "quick word")
        assert find()["summary"] == "1 / 2"
        assert "find.replacement" not in check_layout()
        s.button("find.toggle")
        assert "find.replacement" in check_layout()
        s.key("cmd+left")
        start = position(0, 0)
        s.key("alt+right")
        word = position(5, 5)
        s.key("cmd+right")
        end = position(10, 10)
        s.post("drag", *start, *word)
        position(0, 5)
        s.post("preedit", "にほん", 3)
        x, _ = position(0, 5)
        assert start[0] < x < word[0] and s.post("ime")["composing"]
        assert find()["query"] == "quick word" and s.source() == text
        if opts.capture:
            s.snapshot("Find Japanese composition")
        s.post("commit", "日本")
        assert find()["query"] == "日本 word" and find()["summary"] == "No matches"
        assert not s.post("ime")["composing"]
        s.key("cmd+z")
        assert find()["query"] == "quick word"
        position(0, 5)
        s.post("click", *end)
        s.post("click", *word, "shift")
        position(5, 10)
        s.post("preedit", "temporary", 2)
        s.post("window", "deactivate")
        assert not s.post("ime")["composing"] and not s.post("ime")["enabled"]
        s.post("window", "activate")
        position(5, 10)
        assert find()["query"] == "quick word"
        s.post("drag", *end, *start)
        position(0, 10)
        mid = ((start[0]+word[0])/2, start[1])
        s.post("click", *mid)
        s.post("click", *mid)
        position(0, 5)
        s.post("click", *mid)
        position(0, 10)
        print("PASS", engine, "Find drag, reverse, Shift, repeated clicks, marked range, commit, blur and local undo")

        s.button("edit.find_next")
        assert find()["summary"] == "2 / 2"
        s.key("tab")
        draft = "🦋\ttext\r\nline"
        s.post("paste", draft)
        position(13, 13)
        for _ in range(2):
            s.button("find.toggle")
            assert "find.replacement" not in check_layout()
            assert s.post("state")["pane"] == "find.query"
            assert find()["summary"] == "2 / 2" and find()["query"] == "quick word"
            s.button("find.toggle")
            assert "find.replacement" in check_layout()
            assert find()["replacement"] == draft
        s.key("tab")
        s.key("cmd+z")
        assert find()["replacement"] == ""
        s.key("cmd+shift+z")
        assert find()["replacement"] == draft
        s.post("resize", 640, 460)
        s.post("appearance", "dark")
        s.button("edit.find_case")
        s.button("edit.find_regex")
        assert find()["summary"] == "1 / 1" and find()["regex"] and find()["sensitive"]
        check_layout()
        if opts.capture:
            s.snapshot("Find compact dark")
        s.post("focus", "find.query")
        s.key("cmd+a")
        s.post("text", "(")
        error = find()["summary"]
        b = check_layout()["find.message"]
        assert "match" not in error and error and s.post("hover", b["x"], b["y"])["hint"] == error
        if opts.capture:
            s.snapshot("Find expression error")
        s.button("edit.replace_all")
        assert s.source() == text
        print("PASS", engine, "Find disclosure, insensitive query, independent drafts, compact layout and invalid regex")

        s.button("edit.find_regex")
        s.key("cmd+a")
        long = "abc 👩‍💻 " * 60
        s.post("paste", long)
        count = len(long.encode("utf-16-le"))//2
        x, y = position(count, count)
        assert x < check_layout()["find.message"]["x"]
        s.key("left")
        s.key("left")
        emoji = position(count-6, count-6)
        s.post("drag", *emoji, x, y)
        position(count-6, count)
        s.post("commit", "word")
        assert find()["query"] == long[:-4]+"word"
        s.key("cmd+left")
        pos = position(0, 0)
        s.post("pointer", "down", *pos)
        s.post("open", str(s.path.with_name("Other.typ")))
        wait_for("other file", lambda: s.focused("Other.typ"))
        s.post("pointer", "up", x, y)
        assert s.post("state")["pane"] == "source"
        s.post("focus", "find.query")
        s.key("cmd+z")
        assert find()["query"] == long[:-4]+"word"
        assert s.source() == "quick word\n"
        s.key("escape")
        print("PASS", engine, "scrolled Find, emoji clusters, stale release and clean history on document change")


def refresh(opts):
    import time
    original = "seven one seven\n"
    other = "seven seven seven\n"
    with workspace("A.typ", original, opts, profile={"auto_save": False, "ltex": {"enabled": False}},
                   files={"B.typ": other}) as s:
        engine = "Tinymist" if opts.interactive else "PDFium"
        s.renderer(engine)

        def summary():
            return s.post("find")["find"]["summary"]

        s.key("cmd+alt+f")
        s.post("text", "seven")
        assert summary() == "1 / 2"
        s.post("focus", "source")
        s.post("text", "other")
        assert summary() in ("Searching…", "1 match"), summary()
        wait_for("one remaining match", lambda: summary() == "1 match")
        assert s.selection() == [5, 0]
        s.button("edit.replace_one")
        assert s.source() == "other one seven\n" and s.selection() == [5, 0]
        s.key("cmd+g")
        assert summary() == "1 / 1" and s.selection() == [10, 5]
        if opts.capture:
            s.snapshot("One remaining match")
        s.select(0)
        assert summary() == "1 match", summary()
        s.post("text", "seven ")
        s.post("text", "seven ")
        s.post("open", str(s.path.parent / "B.typ"))
        wait_for("second document", lambda: s.focused("B.typ"))
        assert summary() == "3 matches" and s.selection() == [0, 0]
        if opts.capture:
            s.snapshot("Count on a different document")
        s.key("cmd+g")
        assert summary() == "1 / 3" and s.selection() == [0, 5]
        s.key("cmd+shift+g")
        assert summary() == "3 / 3" and s.selection() == [12, 5]
        time.sleep(.22)
        assert summary() == "3 / 3" and s.source() == other
        s.key("ctrl+shift+tab")
        wait_for("original document", lambda: s.focused("A.typ"))
        s.post("focus", "source")
        s.select(0)
        s.post("text", "x")
        s.key("escape")
        time.sleep(.22)
        assert not s.post("find")["find"]["visible"] and not summary()
        s.restore()
        assert s.path.read_text() == original and (s.path.parent / "B.typ").read_text() == other
        print("PASS", engine, "edit refresh, nonselected count, disabled replace, navigation, tab switch and cancellation")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    refresh(options)
    field_pointer(options)
    field_history(options)
    exercise(options)
