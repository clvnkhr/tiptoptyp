"""Check multiline editing and table formats through the Blood window host."""
import argparse

from document import configure, workspace, wait_for
from window_alignment import PROFILE, pixels

TABLE = "#table(columns: 3, [Time], [Heat], [Status], [Monday], [16°C], [Cool], [Tuesday], [23°C], [Warm])"
MINT = 'rgb("#dcfce7")'


def caret(s, expected=None):
    m = s.post("ime")
    assert m["enabled"] and m["height"] > 0, m
    if expected is not None:
        assert m["selection"] == list(expected), (m, expected)
    return m["x"], m["y"] + m["height"] / 2


def copy(s):
    s.key("cmd+c")
    return s.post("clipboard")["clipboard"]


def json_editor(opts):
    source = "= Energy\n\nOpen settings.\n"
    with workspace("Preferences.typ", source, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.key("cmd+,")
        s.button("settings.json")
        s.button("settings.json.editor")
        s.key("cmd+a")
        original = "abc\nα\n漢字xyz\n👩‍💻: cold"
        s.post("text", original)
        s.key("cmd+home")
        origin = caret(s, (0, 0))
        s.key("right")
        s.key("right")
        x, y = caret(s, (2, 2))
        s.key("down")
        assert caret(s, (5, 5))[1] == y + 18
        s.key("down")
        # The desired X survives the short second line.
        mid = caret(s, (7, 7))
        assert abs(mid[0] - x) <= 4 and mid[1] == y + 36
        s.key("down")
        emoji = caret(s, (17, 17))
        assert emoji[1] == y + 54
        s.key("up")
        assert caret(s, (7, 7)) == mid
        s.post("pointer", "down", *origin)
        s.post("pointer", "move", *mid)
        s.post("pointer", "up", *emoji)
        caret(s, (0, 17))
        assert copy(s) == "abc\nα\n漢字xyz\n👩‍💻"
        s.post("preedit", "温度", 3)
        pos = caret(s, (0, 17))
        assert pos[0] > origin[0] and pos[1] == origin[1] and s.post("ime")["composing"]
        s.post("commit", "温度")
        caret(s, (2, 2))
        s.key("cmd+a")
        assert copy(s) == "温度: cold"
        s.key("cmd+z")
        s.key("cmd+a")
        assert copy(s) == original
        s.post("paste", '{\n  "description": "Heat equation",\n  "language": "Japanese"\n}')
        s.key("cmd+home")
        s.key("down")
        s.key("cmd+right")
        for _ in range(2):
            s.key("left")
        for _ in range(13):
            s.key("shift+left")
        assert copy(s) == "Heat equation"
        s.post("preedit", "熱方程式", 6)
        pos = caret(s)
        assert pos[1] == origin[1] + 18 and s.post("ime")["composing"]
        if opts.capture:
            s.snapshot("Composition in JSON")
        s.key("cmd+f")
        assert not s.post("ime")["composing"]
        s.key("escape")
        assert not s.post("ime")["composing"]
        s.key("cmd+a")
        text = "start " + "abc def " * 100 + "last"
        s.post("paste", text)
        s.key("cmd+home")
        s.key("down")
        after = s.post("ime")
        assert after["y"] > origin[1] and 0 < after["selection"][0] < len(text), after
        s.key("up")
        assert caret(s, (0, 0)) == origin
        s.post("resize", 685, 391)
        s.key("cmd+a")
        s.post("paste", "\n".join(f"Temperature at {i:02d} h · 20 °C" for i in range(42)))
        bottom = caret(s)
        for i in range(1, 4):
            s.key("up")
            assert caret(s)[1] == bottom[1] - i * 18
        s.post("text", "!")
        assert caret(s)[1] == bottom[1] - 54
        s.key("cmd+z")
        assert caret(s)[1] == bottom[1] - 54
        s.key("cmd+w")
        assert s.source() == source
        print("PASS measured soft wraps, short rows, retained columns, drag in both scripts, composition, UTF-16 undo and owner change", flush=True)


def cell_input(opts):
    with workspace("Data.typ", TABLE, opts, profile=PROFILE) as s:
        s.select(0)
        s.trigger("edit.edit_table")
        assert s.focused("Table workbench")
        assert not s.post("table")["table"]["changed"]
        s.key("cmd+left")
        left = caret(s, (0, 0))
        s.key("cmd+right")
        right = caret(s, (4, 4))
        s.post("drag", *right, *left)
        assert copy(s) == "Time"
        s.post("preedit", "時刻", 3)
        assert s.post("ime")["composing"] and s.post("table")["table"]["cells"][0]["value"] == "Time"
        s.post("commit", "時刻")
        assert s.post("table")["table"]["cells"][0]["value"] == "時刻"
        assert s.post("table")["table"]["changed"]
        s.key("cmd+z")
        assert s.post("table")["table"]["cells"][0]["value"] == "Time"
        assert not s.post("table")["table"]["changed"]
        s.post("preedit", "時刻", 6)
        s.key("tab")
        assert not s.post("ime")["composing"] and s.post("table")["table"]["position"] == 1
        s.post("cell", 2, 0, "shift")
        assert s.post("table")["table"]["range"] == "A1:B3"
        s.button("Import Markdown")
        s.post("paste", "Day | Temperature\n---|---\nMonday | 16°C")
        s.key("cmd+home")
        start = caret(s)
        s.key("down")
        assert caret(s)[1] == start[1] + 18
        s.button("Back")
        s.button("Cancel")
        assert s.source() == TABLE
        print("PASS active cell hit testing, marked text, commit, local undo, cell handoff, multiline import and cancellation", flush=True)


def footer(opts, s, label):
    event = s.post("snapshot")
    print("Capture", label, event["path"], flush=True)
    data, width, height, scale = pixels(opts.binary, event)
    center = s.controls()["table.cancel"]["y"]
    rows = []
    for y in range(height-43*scale, height-5*scale):
        start = 4*y*width
        bg = data[start+4*scale:start+4*scale+3]
        if any(max(abs(data[start+4*x+j]-bg[j]) for j in range(3)) >= 60
               for x in range(12*scale, 200*scale)):
            rows.append(y)
    assert rows, label
    ink = (rows[0]+rows[-1]+1)/(2*scale)
    assert abs(ink-center) <= 2, (label, ink, center)


def table_menu(opts):
    mode = "Dark" if opts.interactive else "Light"
    with workspace("Energy.typ", TABLE, opts, profile={**PROFILE, "interface_theme": mode}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(0)
        s.trigger("edit.edit_table")
        s.button("Remove")
        assert "table.remove_row" in s.controls()
        s.button("Format")
        assert "table.remove_row" not in s.controls()
        s.button("table.menu.fill")
        m = s.post("menu")["menu"]
        assert m["title"] == "Background" and m["count"] == 6
        x, y, w, h = m["anchor"]
        a, b, width, height = m["bounds"]
        assert a <= x <= a + width and b >= y + h and b + height < 560
        assert not s.post("ime")["enabled"]
        if opts.capture:
            footer(opts, s, "Table background")
        assert not s.post("table")["table"]["changed"]
        mint = s.controls()["menu.item." + MINT]
        s.post("pointer", "down", mint["x"], mint["y"])
        s.post("resize", 675, 430)
        s.post("pointer", "up", mint["x"], mint["y"])
        assert not s.menu_open("Background")
        s.button("table.menu.fill")
        assert s.post("menu")["menu"]["selected"] == "Default"
        assert not s.post("table")["table"]["changed"]
        s.key("down")
        s.key("down")
        s.key("down")
        assert s.post("menu")["menu"]["selected"] == MINT
        s.key("enter")
        assert not s.menu_open("Background")
        s.button("table.menu.fill")
        assert s.post("menu")["menu"]["selected"] == MINT
        s.key("escape")
        s.button("table.menu.align")
        s.button("Center")
        s.button("table.menu.inset")
        s.button("5pt")
        assert s.post("table")["table"]["changed"]
        if opts.capture:
            footer(opts, s, "Formatted draft")
        s.button("Apply")
        wait_for("table applied", lambda: s.focused("Energy.typ"))
        text = s.source()
        assert text.count(MINT) == 1 and "align: center" in text and "inset: 5pt" in text, text
        s.key("cmd+z")
        assert s.source() == TABLE and s.path.read_text() == TABLE
        print("PASS anchored table menus, keyboard, swatches, stale release, selected values, one-cell formatting and undo", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    json_editor(options)
    cell_input(options)
    table_menu(options)
