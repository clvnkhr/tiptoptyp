"""Exercise the original undo_history interactions through hidden Blood UI."""
import argparse
import time

from document import configure, workspace, wait_for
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
    print("PASS reveal current, preserve manual scroll, caret boundary and alternate redo")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    branches(options)
    follow(options)
