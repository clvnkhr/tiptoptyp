"""macOS keyboard movement at the hidden Blood window's event inbox."""

from document import workspace
from sticky import units


def shortcuts(opts):
    text = "= Editing\n\nAlpha beta gamma\nx\n0123456789012345\n\n" + "paragraph " * 40 + "\n"
    profile = dict(auto_save=False, line_wrap=True, floating_status_history=False, ltex=dict(enabled=False))
    with workspace("Keys.typ", text, opts, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("resize", 1120, 750)
        start, end = text.index("Alpha"), text.index("\nx\n")
        point = start + 8

        def press(key):
            s.post("window", "key", "editor", key)

        def expect(key, caret, anchor=None):
            press(key)
            anchor = caret if anchor is None else anchor
            want = [min(caret, anchor), abs(caret-anchor)]
            assert s.selection() == want, (key, s.selection(), want)
            assert s.post("state")["pane"] == "source"

        for key, dest in [
            ("cmd+left", start), ("cmd+right", end), ("cmd+up", 0), ("cmd+down", len(text)),
            ("alt+left", start+6), ("option+right", start+10), ("option+up", start), ("alt+down", end),
            ("ctrl+a", start), ("ctrl+e", end), ("ctrl+b", point-1), ("ctrl+f", point+1),
            ("ctrl+p", start-1), ("control+n", end+2)
        ]:
            s.select(point)
            expect(key, dest)
            s.select(point)
            expect("shift+"+key, dest, point)
        s.select(point)
        expect("shift+alt+left", start+6, point)
        expect("shift+alt+left", start, point)
        expect("shift+alt+right", start+5, point)
        expect("shift+right", start+6, point)
        expect("shift+cmd+right", end, point)
        expect("shift+left", end-1, point)
        expect("left", point)
        expect("down", end+2)
        expect("down", end+3+8)
        expect("up", end+2)
        expect("up", point)
        assert s.source() == text

        # An identical byte at a wrap can be at the end of the first
        # row or the beginning of the second. Check the actual IME anchor.
        paragraph = text.index("paragraph")
        s.select(paragraph+2)
        first = s.post("ime")
        press("cmd+right")
        stop = s.selection()[0]
        after = s.post("ime")
        assert paragraph+2 < stop < len(text)-1 and after["y"] == first["y"] and after["x"] > first["x"]
        if opts.capture:
            s.snapshot("End of first wrapped line")
        expect("cmd+left", paragraph)
        s.select(stop+2)
        expect("cmd+left", stop)
        assert s.post("ime")["y"] > first["y"]
        expect("alt+up", paragraph)
        expect("ctrl+e", len(text)-1)
        expect("ctrl+a", paragraph)
        print("PASS macOS arrows, selection direction, paragraph and visual line edges, retained column", flush=True)

        for key, lo, hi in [
            ("option+backspace", start+6, point), ("option+delete", point, start+10),
            ("cmd+backspace", start, point), ("cmd+delete", point, end),
            ("ctrl+h", point-1, point), ("ctrl+d", point, point+1), ("ctrl+u", start, point),
        ]:
            s.select(point)
            expect(key, lo)
            assert s.source() == text[:lo]+text[hi:], key
            press("cmd+z")
            assert s.source() == text
        s.select(point, 2)
        expect("cmd+backspace", point)
        assert s.source() == text[:point]+text[point+2:]
        press("cmd+z")
        s.select(point)
        clip = s.post("clipboard")["clipboard"]
        expect("ctrl+k", point)
        assert s.source() == text[:point]+text[end:]
        expect("ctrl+y", end)
        assert s.source() == text and s.post("clipboard")["clipboard"] == clip
        expect("ctrl+k", end)
        assert s.source() == text[:end]+text[end+1:]
        expect("ctrl+y", end+1)
        assert s.source() == text
        s.select(point)
        expect("ctrl+o", point)
        assert s.source() == text[:point]+"\n"+text[point:]
        press("cmd+z")
        assert s.source() == text
        s.select(point)
        expect("ctrl+t", point+1)
        assert s.source() == text[:point-1]+"te"+text[point+1:]
        press("cmd+z")
        assert s.source() == text
        s.select(end)
        s.post("text", "🧑‍🌾e\u0301")
        expect("ctrl+b", end+units("🧑‍🌾"))
        expect("shift+left", end, end+units("🧑‍🌾"))
        expect("ctrl+d", end)
        assert s.source() == text[:end]+"e\u0301"+text[end:]
        expect("delete", end)
        assert s.source() == text
        print("PASS word and line deletion, kill and yank, open line, transpose, undo, emoji and combining marks", flush=True)

        s.select(paragraph, 9)
        press("cmd+e")
        assert s.post("find")["find"]["query"] == "paragraph"
        assert s.post("state")["pane"] == "source"
        expect("cmd+g", paragraph+19, paragraph+10)
        expect("cmd+shift+g", paragraph+9, paragraph)
        s.select(point)
        press("cmd+f")
        press("cmd+a")
        s.post("text", "Alpha beta")
        for key, sel in [("cmd+left", [0, 0]), ("alt+right", [5, 5]), ("shift+ctrl+e", [5, 10]),
                         ("ctrl+k", [5, 5]), ("ctrl+y", [10, 10]), ("cmd+shift+up", [0, 10]),
                         ("right", [10, 10]), ("option+backspace", [6, 6])]:
            press(key)
            assert s.post("ime")["selection"] == sel, (key, s.post("ime"))
        assert s.post("find")["find"]["query"] == "Alpha "
        assert s.source() == text
        press("escape")
        print("PASS standard macOS text bindings also edit the focused Find field in isolation", flush=True)
