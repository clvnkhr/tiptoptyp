"""Explorer sections and folder drops driven by private window events."""
import argparse
from document import configure, wait_for, workspace
from explorer import target
from settings_search import prefs, search

IDS = ["files", "git", "contents", "subfiles", "symbols", "packages", "tags", "references", "draw_symbol", "undo_history"]
PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "explorer_order": [*IDS[2::-1], *IDS[3:]]}
SOURCE = "= First\n\n== Nested\n\n= Second\n"


def order(s):
    bars = sorted((c for c in s.controls().values() if c["name"].startswith("shelf.") and c["name"] != "shelf.pop"),
                  key=lambda c: c["y"])
    return [IDS[int(c["name"].split(".")[1])] for c in bars]


def drag(s, start, end, during=None):
    s.post("pointer", "down", start["x"], start["y"])
    for t in [0.25, 0.5, 0.75, 1]:
        s.post("pointer", "move", start["x"]*(1-t)+end["x"]*t, start["y"]*(1-t)+end["y"]*t)
    if during:
        during()
    s.post("pointer", "up", end["x"], end["y"])


def test(opts):
    with workspace("Chapters.typ", SOURCE, opts, {"drafts/inside.typ": "= Inner", "x.txt": "x"}, PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        base = PROFILE["explorer_order"]
        assert order(s) == base
        s.trigger("editor.toggle_vim_mode")
        for key, destination in [("h", "rail.2"), ("j", "rail.1"), ("j", "rail.0"), ("k", "rail.1"),
                                 ("k", "rail.2"), ("l", "source")]:
            s.key("ctrl+w")
            s.key(key)
            wait_for("Vim pane " + destination, lambda: s.post("state")["pane"] == destination, 2)
        s.post("focus", "preview")
        s.key("ctrl+w")
        s.post("window", "deactivate")
        s.post("window", "activate")
        s.post("text", "h")
        assert s.post("state")["pane"] == "preview"
        s.key("ctrl+w")
        s.post("text", "h")
        wait_for("fresh Vim pane chord", lambda: s.post("state")["pane"] == "source")
        print("PASS Blur cancels an unfinished pane chord and a fresh chord still moves focus")
        s.trigger("editor.toggle_vim_mode")
        assert s.source() == SOURCE
        print("PASS Vim follows reordered sections in both directions and leaves section search closed", flush=True)
        a, b = s.controls()["shelf.9"], s.controls()["shelf.1"]
        drag(s, a, b, lambda: s.key("escape"))
        drag(s, a, b, lambda: s.post("window", "deactivate"))
        s.post("window", "activate")
        drag(s, a, {"x": 570, "y": 420})
        drag(s, a, b, lambda: s.post("resize", 1270, 850))
        assert order(s) == base and prefs(s)["explorer_order"] == base
        drag(s, s.controls()["shelf.9"], s.controls()["shelf.1"],
             lambda: opts.capture and s.snapshot("reorder"))
        moved = [base[0], base[-1], *base[1:-1]]
        wait_for("persist drag", lambda: order(s) == prefs(s)["explorer_order"] == moved)
        assert target(s, "Chapters.typ")
        s.button("shelf.0")
        assert not target(s, "Chapters.typ")
        drag(s, s.controls()["shelf.2"], s.controls()["shelf.9"])
        assert order(s) == [moved[1], moved[0], *moved[2:]]
        assert not target(s, "Chapters.typ")
        s.button("shelf.0")
        assert target(s, "Chapters.typ")
        s.key("cmd+,")
        assert search(s, "Explorer order")["results"] == 10
        s.key("enter")
        s.key("space")
        if opts.capture:
            s.snapshot("shelf-positions")
        s.post("text", "Reset section order")
        s.key("enter")
        wait_for("reset all positions", lambda: prefs(s)["explorer_order"] == IDS)
        search(s, "Explorer order")
        s.key("enter")
        s.key("space")
        s.key("down")
        s.key("enter")
        expected = [IDS[1], IDS[0], *IDS[2:]]
        wait_for("keyboard reorder", lambda: prefs(s)["explorer_order"] == expected)
        s.key("cmd+w")
        assert order(s) == expected
        if opts.capture:
            s.snapshot("ordered")
        print("PASS profile order, cancellation, drag both ways, persistent collapse, keyboard reorder and reset", flush=True)
        root = s.path.parent
        folder = target(s, "drafts")
        source = target(s, "Chapters.typ")
        drag(s, source, folder, lambda: s.key("escape"))
        drag(s, source, target(s, "x.txt"))
        assert s.path.is_file() and not (root / "drafts/Chapters.typ").exists()
        drag(s, source, folder, lambda: opts.capture and s.snapshot("move-file"))
        dest = root / "drafts/Chapters.typ"
        wait_for("drop into folder", lambda: dest.is_file() and target(s, "inside.typ"))
        assert s.source() == dest.read_text() == SOURCE and not s.path.exists()
        assert dest.samefile(s.post("state")["chrome"]["tabs"][0]["path"])
        drag(s, target(s, "Chapters.typ"), s.controls()["shelf.0"])
        wait_for("drop back to root", lambda: s.path.is_file() and not dest.exists())
        assert s.source() == s.path.read_text() == SOURCE
        saved = prefs(s)
    with workspace("Reopened.typ", SOURCE, opts, profile=saved) as reopened:
        assert order(reopened) == expected
        print("PASS folder drops and cancellation, open tab follows both moves, fresh process restores order", flush=True)


if __name__ == "__main__":
    test(configure(argparse.ArgumentParser()))
