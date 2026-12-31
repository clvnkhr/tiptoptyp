"""Exercise the original undo_history interactions through hidden Blood UI."""
import argparse
import time

from document import configure, workspace, wait_for, status_anchor
from versions import PROFILE, digest

FIRST = "aaaaa"
EARLIER = FIRST + " earlier branch"
LATER = FIRST + " newer branch"


def branches(opts):
    with workspace("branches.typ", "", opts, profile=PROFILE) as s:
        owner = s.post("state")["owner"]
        s.button("Undo History")
        s.button("source")

        def check(node, source):
            state = s.post("state")
            hist = s.post("history")
            assert hist["tree"]["key"]["owner"] == state["owner"] == owner
            assert hist["tree"]["current"] == node and node in hist["visible"], hist
            assert state["chrome"]["tabs"][0]["dirty"] == (node != 0)
            assert len(state["chrome"]["tabs"]) == 1 and s.source() == source and not s.path.read_bytes()
            if hist["comparison"] is None:
                assert s.controls()[f"undo.{node}"]["hint"].startswith("Current")
            return hist

        for _ in range(5):
            s.post("text", "a")
            time.sleep(.12)
        assert check(1, FIRST)["tree"]["key"]["revision"] == 6
        s.key("cmd+z")
        check(0, "")
        s.key("cmd+shift+z")
        check(1, FIRST)
        s.post("paste", " earlier branch")
        check(2, EARLIER)
        s.key("cmd+z")
        check(1, FIRST)
        s.post("paste", " newer branch")
        hist = check(3, LATER)
        assert hist["visible"] == [0, 1, 2, 3] and hist["tree"]["parents"] == [0, 0, 1, 1] and hist["lanes"] == 2
        before = s.controls()
        assert before["undo.2"]["x"] > before["undo.3"]["x"] == before["undo.1"]["x"]
        hit = before["undo.2"]
        s.post("context", hit["x"], hit["y"])
        s.button("context.undo.compare")
        assert check(3, LATER)["comparison"] == {"earlier": 2, "later": 3}
        side = s.post("versions")
        assert not side["split"], "Unified history review follows the Git diff setting"
        assert side["older"]["digest"] == digest(EARLIER) and side["newer"]["digest"] == digest(LATER)
        for n, label in ((2, "− Earlier"), (3, "+ Later")):
            hit = s.controls()[f"undo.{n}"]
            assert hit["hint"].startswith(label)
            assert all(hit[k] == before[f"undo.{n}"][k] for k in ("x", "y", "height", "width"))
        if opts.capture:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.snapshot("undo branches")
        s.button("versions.select.newer")
        s.button("versions.choice.newer.2")
        assert check(3, LATER)["comparison"] == {"earlier": 2, "later": 2}
        assert "Both" in s.controls()["undo.2"]["hint"]
        s.key("escape")
        assert check(3, LATER)["comparison"] is None and s.post("state")["pane"] == "source"
        s.button("undo.2")
        check(2, EARLIER)
        assert s.selection() == [len(EARLIER), 0]
        assert s.post("state")["chrome"]["status"].startswith("Restored edit from ")
        for shortcut in ("cmd+z", "cmd+shift+z"):
            s.key(shortcut)
            time.sleep(.04)
            s.key(shortcut)
            check(0, "") if shortcut == "cmd+z" else check(2, EARLIER)
        s.button("undo.3")
        check(3, LATER)
        s.key("cmd+z")
        check(1, FIRST)
        s.key("cmd+shift+z")
        check(3, LATER)
        s.trigger("view.compare_undo_versions")
        assert check(3, LATER)["comparison"] == {"earlier": 1, "later": 3}
        s.button("versions.close")
        s.trigger("view.undo_history")
        assert s.post("state")["pane"] == "undo"
        s.key("up")
        s.key("shift+f10")
        s.key("enter")
        assert check(3, LATER)["comparison"] == {"earlier": 2, "later": 3}
        s.key("escape")
        s.button("undo.0")
        check(0, "")
        s.button("Undo History")
    print("PASS five strokes grouped, sibling lanes, menu and keyboard diff, markers, caret, rapid undo and redo")


def follow(opts):
    with workspace("many.txt", "", opts) as s:
        s.button("Undo History")
        s.button("source")
        for i in range(27):
            s.post("paste", str(i))
        h = s.post("history")
        assert h["start"] > 0 and h["visible"][-1] == 27
        point = s.controls()["undo.27"]
        s.post("window", "wheel", "editor", point["x"], point["y"], 0, -.25)
        assert abs(s.post("history")["top"] - (h["top"] - .25)) < .01
        s.post("window", "wheel", "editor", point["x"], point["y"], 0, -1.25, 16)
        assert abs(s.post("history")["top"] - (h["top"] - 20.25)) < .01
        # Drag the scrollbar inside this history shelf. Moving the thumb
        # must not restore an edit or activate the adjacent caption.
        from scroll_tracks import drag, tracks

        rail = next(t for t in tracks(s) if 0 < t["x"] - point["x"] < 230
                    and abs(t["y"] - point["y"]) < t["height"]/2)
        drag(s, rail, .82, .05)
        assert s.post("history")["top"] == 0
        drag(s, rail, .03, .99)
        assert s.post("history")["top"] == h["top"]
        assert s.post("history")["tree"] == h["tree"]
        if opts.capture:
            print("Capture", "history-track", s.post("snapshot")["path"], flush=True)
        s.post("wheel", 0, -1300, point["x"], point["y"])
        assert s.post("history")["start"] == 0
        time.sleep(.33)
        assert s.post("history")["start"] == 0
        s.button("undo.0")
        assert s.source() == ""
        s.post("text", "α")
        s.post("text", "β")
        assert s.post("history")["visible"][-1] == 28
        s.key("left")
        s.key("right")
        s.post("text", "水")
        assert s.post("history")["tree"]["current"] == 29
        s.key("cmd+z")
        assert s.source() == "αβ"
        s.key("cmd+z")
        assert s.source() == ""
        s.trigger("edit.redo_alternate")
        assert s.source() == "0"
        s.key("cmd+z")
        assert s.source() == ""
    print("PASS reveal current, fractional scroll, thumb reversal, caret boundary and alternate redo")


def expand(s):
    controls = s.post("controls")["controls"]
    header = next(c for c in controls if c["name"] == "shelf.9")
    button = next(c for c in controls if c["name"] == "shelf.pop" and c["y"] == header["y"])
    s.post("click", button["x"], button["y"])


def descriptions(opts):
    source = "= The heat equation\n\n$partial_t u = Delta u$\n"
    theme = "ocean-light" if opts.interactive else "forest-dark"
    engine = "Tinymist" if opts.interactive else "PDFium"
    prefs = dict(PROFILE, floating_status=dict(hold_seconds=45))
    with workspace("Energy.typ", source, opts, profile=prefs, extra=("--ui-theme", theme)) as s:
        s.renderer(engine)
        s.post("resize", 1056, 680)
        s.button("Undo History")
        s.button("source")
        s.key("cmd+down")
        s.post("paste", "\n== Initial data\n")
        s.post("paste", "Assume the function is smooth.\n")
        s.post("paste", "Take compactly supported data.\n")
        s.key("cmd+z")
        s.post("paste", "\n== Conservation of mass\n")
        s.post("paste", "The integral stays constant.\n")
        s.select(s.source().index("smooth"), 6)
        s.post("paste", "continuous")
        wait_for("history captions", lambda: "undo.note.6" in s.controls())
        assert s.post("history")["labels"] == "full"

        def anchor():
            return status_anchor(s.post("status")["status"])

        origin = anchor()
        for _ in range(2):
            s.button("Undo History")
            assert anchor() == origin
        wait_for("restored history captions", lambda: "undo.note.6" in s.controls())
        if opts.capture:
            s.snapshot("Short history beside messages")
        expand(s)
        wait_for("expanded", lambda: "undo.note.0" in s.controls())
        assert anchor() == origin
        before = s.post("history")
        assert before["visible"] == list(range(7)) and before["notes"] == 7
        assert before["lanes"] == 2 and before["hint"] is None
        assert "continuous" not in str(before)
        caret = s.selection()
        label = s.controls()["undo.note.6"]
        s.post("hover", label["x"], label["y"])
        info = s.post("history")["hint"]
        assert info["node"] == 6 and info["bounds"][0] > label["x"]+label["width"]/2
        if opts.capture:
            s.snapshot("Replacement detail")
        s.post("hover", 500, 320)
        assert not s.post("history")["hint"] and s.selection() == caret
        c = s.controls()["undo.note.3"]
        s.post("context", c["x"], c["y"])
        assert "context.undo.compare" in s.controls() and not s.post("history")["hint"]
        s.key("escape")
        s.post("click", c["x"], c["y"])
        assert s.post("history")["tree"]["current"] == 3 and "compactly" in s.source()
        s.button("undo.6")
        assert "continuous" in s.source()
        s.trigger("view.explorer")
        wait_for("retire page", lambda: not s.post("history")["notes"])
        s.trigger("view.explorer")
        wait_for("recreate page", lambda: "undo.note.6" in s.controls())
        assert s.post("history")["tree"]["current"] == 6
        s.restore()
        print("PASS", engine, "inline history, replacement details, label context, branch restore, close and reopen")

    with workspace("Branches.typ", source, opts, profile=PROFILE, extra=("--ui-theme", theme)) as s:
        s.renderer(engine)
        s.post("resize", 1056, 680)
        s.button("Undo History")
        s.button("source")
        s.key("cmd+down")
        for i in range(7):
            s.post("paste", f"\n== Step {i+1}\n")
        for i in reversed(range(7)):
            s.key("cmd+z")
            s.post("paste", f"\n== Alternative proof {i+1}\n")
            s.key("cmd+z")
        s.key("cmd+shift+z")
        expand(s)
        wait_for("dense history", lambda: s.post("history")["notes"] == 15)
        info = s.post("history")
        assert info["lanes"] == 8 and info["labels"] == "hover"
        assert not any(name.startswith("undo.note.") for name in s.controls())
        c = s.controls()["undo.7"]
        s.post("hover", c["x"], c["y"])
        assert s.post("history")["hint"]["node"] == 7
        if opts.capture:
            s.snapshot("Dense history hover")
        s.post("focus", "undo.7")
        s.key("up")
        assert s.post("history")["hint"]["node"] == 6
        assert s.post("history")["tree"]["current"] == 14
        s.key("escape")
        wait_for("hide card", lambda: not s.post("history")["hint"])
        splitter = s.controls()["split.sidebar"]
        x, y = splitter["x"], splitter["y"]
        s.post("drag", x, y, x+172, y)
        wait_for("more room", lambda: "undo.note.7" in s.controls())
        assert s.post("history")["labels"] == "full"
        assert s.controls()["undo.7"]["x"] == c["x"]
        if opts.capture:
            s.snapshot("Dense history widened")
        s.restore()
        print("PASS", engine, "eight lanes, hover only, keyboard note, Escape and adaptive return without moving nodes")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    descriptions(options)
    branches(options)
    follow(options)
