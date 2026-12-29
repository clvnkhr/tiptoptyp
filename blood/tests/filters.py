import argparse
from document import configure, workspace, wait_for

PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}
SOURCE = "= Chapter\n\nFilters in several places.\n"


def files_filter(s):
    def visible():
        names = [c["hint"] for c in s.post("controls")["controls"] if c["name"] == "explore"
                 and c["hint"].endswith(" document.txt")]
        return names[0].removesuffix(".txt") if len(names) == 1 else ""
    wait_for("filtered workspace files", visible)
    return visible()


def exercise(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    with workspace("Fields.typ", SOURCE, opts, files={"format document.txt": "", "文 document.txt": ""},
                   profile=PROFILE) as s:
        s.renderer(engine)

        def press(key, start, end):
            if key:
                s.key(key)
            ime = s.post("ime")
            assert ime["enabled"] and ime["selection"] == [start, end], ime
            return ime["x"], ime["y"] + ime["height"] / 2

        def check(label, target, query):
            s.post("text", "format document")
            assert query() == "format document"
            left = press("cmd+left", 0, 0)
            right = press("alt+right", 6, 6)
            box = s.controls()[target]
            assert abs(left[1] - box["y"]) <= 1, (left, box)
            s.post("drag", *right, *left)
            press("", 0, 6)
            s.post("preedit", "字体", 3)
            x, _ = press("", 0, 6)
            assert left[0] < x < right[0] and s.post("ime")["composing"]
            assert query() == "format document"
            if opts.capture:
                s.snapshot(label + " composing")
            s.post("preedit", "", 0)
            s.post("commit", "文")
            assert query() == "文 document", query()
            s.key("cmd+z")
            assert query() == "format document"
            press("", 0, 6)
            s.post("pointer", "down", *left)
            s.key("cmd+a")
            s.post("pointer", "up", *right)
            press("", 0, 15)
            assert s.source() == SOURCE
            print("PASS", engine, label, "measured drag, preedit, manual commit, undo and interrupted release")

        s.key("cmd+shift+p")
        wait_for("Commands", lambda: s.menu_open("Commands"))
        check("Commands", "menu.query", lambda: s.post("menu")["menu"]["query"])
        s.key("escape")
        assert not s.post("ime")["composing"]
        s.button("rail.find.0")
        check("Files", "rail.search", lambda: files_filter(s))
        s.key("escape")
        assert s.post("state")["pane"] == "source"
        for panel in ["Problems", "Activity"]:
            s.trigger("view." + panel.lower())
            s.key("cmd+f")
            check(panel, "panel.search", lambda: s.post("panel")["query"])
            s.key("escape")
            assert not s.post("ime")["enabled"]
            assert s.post("state")["pane"] == panel
        assert s.source() == SOURCE == s.path.read_text()


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
