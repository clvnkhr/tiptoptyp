"""Window-local navigation, drag lifetime, preview identity and tab actions."""
import argparse
import json
import subprocess
from pathlib import Path
import time

from document import ROOT, configure, workspace, wait_for

PREFS = {"ltex": {"enabled": False}, "fixed_tab_width": True, "floating_status_history": False}


def chrome(s):
    return s.post("state")["chrome"]


def order(s):
    return [t["name"] for t in chrome(s)["tabs"]]


def hits(s, name="select"):
    return [h for h in s.post("controls")["controls"] if h["name"] == "tabs." + name]


def visible(s):
    return [Path(c["hint"]).name for c in hits(s)]


def point(cell):
    return cell["x"], cell["y"]


def left(s):
    first = hits(s)[0]
    return first["x"] - first["width"] / 2 + 1, first["y"]


def right(s):
    last = hits(s, "close")[-1]
    return last["x"] + last["width"] / 2 - 1, last["y"]


def start(s, source, destination):
    s.post("pointer", "down", *point(source))
    s.post("pointer", "move", *destination)


def rest(s):
    wait_for("tab animation to stop", lambda: not s.post("cues")["scheduled"], timeout=3)


def many(opts):
    files = {f"Paper{i:02}.txt": str(i) for i in range(14)}
    with workspace("Original.typ", "= An edition\n", opts, files, PREFS, extra=("--ui-theme", "forest-dark")) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        initial = chrome(s)["preview_owner"]
        s.post("resize", 1150, 680)
        for name in files:
            s.post("open", str(s.path.parent / name))
        original = order(s)
        shown = visible(s)
        assert 1 < len(shown) < len(original) and shown[-1] == original[-1]
        assert not hits(s, "pin") and hits(s, "list")
        s.post("wheel", -1600, 0, *point(hits(s)[0]))
        assert visible(s)[0] == original[0] and len(hits(s, "pin")) == 1
        assert s.source() == "13" and chrome(s)["preview_owner"] == initial
        s.button("tabs.list")
        s.button(original[-1])
        assert visible(s) == shown and s.source() == "13"
        s.post("wheel", -1600, 0, *point(hits(s)[0]))
        s.post("wheel", 0, 900, *point(hits(s)[0]))
        assert visible(s) == shown
        start(s, hits(s)[-1], left(s))
        wait_for("first edge advance", lambda: visible(s) != shown)
        s.key("escape")
        s.post("pointer", "up", *left(s))
        assert visible(s) == shown and order(s) == original
        for command in ["blur", "resize"]:
            start(s, hits(s)[-1], left(s))
            if command == "blur":
                s.post("window", "deactivate")
                s.post("window", "activate")
            else:
                s.post("resize", 1162, 681)
            s.post("pointer", "up", *left(s))
        time.sleep(.43)
        assert order(s) == original and visible(s) == shown
        print("PASS wheel, hidden tabs, Escape, resize, lost focus and superseded edge timer", flush=True)

        start(s, hits(s)[-1], left(s))
        wait_for("drag reaches first tab without more movement", lambda: visible(s)[0] == original[0])
        if opts.capture:
            s.snapshot("tab-edge")
        s.post("pointer", "up", *left(s))
        rest(s)
        expected = [original[-1]] + original[:-1]
        assert order(s) == expected and visible(s)[0] == original[-1], (order(s), visible(s))
        assert s.source() == "13" and chrome(s)["preview_owner"] == initial
        # Move an inactive tab forward. Keep the active source and preview.
        source = hits(s)[1]
        start(s, source, right(s))
        wait_for("drag to last slot", lambda: visible(s)[-1] == expected[-1])
        s.post("pointer", "up", *right(s))
        rest(s)
        expected = [expected[0]] + expected[2:] + [expected[1]]
        assert order(s) == expected and visible(s)[-1] == expected[-1], (order(s), visible(s))
        assert s.source() == "13" and chrome(s)["preview_owner"] == initial
        s.post("resize", 1430, 681)
        assert len(hits(s)) >= 3
        # The final movement may be delivered with mouse-up, even over a close button.
        s.post("pointer", "down", *point(hits(s)[-1]))
        s.post("pointer", "up", *point(hits(s, "close")[0]))
        assert order(s)[-len(hits(s))+1] == "Original.typ" and len(order(s)) == 15, (order(s), visible(s))
        rest(s)
        stable = order(s)
        a = hits(s)[-1]
        s.post("drag", *point(a), 800, 140)
        assert order(s) == stable and s.source() == "13"
        s.button("tabs.list")
        s.button("Original.typ")
        wait_for("return to original source", lambda: s.focused("Original.typ"))
        assert "Original.typ" in visible(s)
        print("PASS both drag directions, inactive drop, release over close, outside cancellation, tab list, preview identity", flush=True)


def labels(opts):
    prefs = {**PREFS, "fixed_tab_width": False}
    files = {"a.typ": "Short", "Longer Third document.txt": "Notes"}
    with workspace("First.typ", "= First\n", opts, files, prefs, extra=("--ui-theme", "forest-dark")) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("resize", 1550, 704)
        for file in files:
            s.post("open", str(s.path.parent / file))
        original = order(s)
        main = chrome(s)["preview_owner"]

        def shown():
            return [Path(c["hint"]).name for c in sorted(hits(s), key=lambda h: h["x"])]

        def event(kind, pt):
            s.post("window", kind, "editor", *pt)

        a, b, c = original
        src, dst = map(point, hits(s)[:2])
        def native_drag(control="select"):
            frame = s.post("frame")["frame"]
            titles = hits(s)
            buttons = hits(s, "close")
            assert titles and frame["titleHits"]
            for h in titles + buttons + hits(s, "pin"):
                assert any(x <= h["x"] < x+w and y <= h["y"] < y+height
                           for x, y, w, height in frame["titleHits"]), h
            gap = buttons[0]["x"] + buttons[0]["width"]/2 + 2
            pair = hits(s, control)
            frame.update(source=round(pair[0]["x"]), target=round(pair[1]["x"]), gap=round(gap))
            subprocess.run([ROOT / "blood/out/window-input", "--title"], input=json.dumps(frame),
                           text=True, check=True, timeout=12)

        native_drag()
        initial = {part: hits(s, part)[0]["x"] for part in ("select", "pin", "close")}
        event("down", src)
        for dx in (8, 27, 13, 36):
            event("move", (src[0]+dx, src[1]))
            for part, x in initial.items():
                assert abs(hits(s, part)[0]["x"] - x - dx) <= 1, (part, dx, hits(s, part))
            assert point(hits(s)[1]) == dst and order(s) == original
        if opts.capture:
            s.snapshot("tab-grab")
        event("move", (src[0]+99, src[1]))
        # The grabbed tab moves immediately. The crossed neighbor moves
        # over subsequent host frames while the pointer stays still.
        assert abs(hits(s)[0]["x"] - src[0] - 99) <= 1
        assert s.post("cues")["scheduled"]
        mid = []
        end = time.monotonic() + 2
        while time.monotonic() < end and s.post("cues")["scheduled"]:
            mid.append(hits(s)[1]["x"])
            time.sleep(.012)
        rest(s)
        last = hits(s)[1]["x"]
        assert any(last+1 < x < dst[0]-1 for x in mid), (last, mid)
        assert all(y <= x for x, y in zip(mid, mid[1:]))
        assert shown() == [b, a, c] and order(s) == original, (shown(), order(s))
        if opts.capture:
            s.snapshot("tab-crossing")
        event("move", dst)
        for step in (-1, 0, 1):
            event("move", (dst[0]+step, dst[1]+10))
            assert shown() == [b, a, c]
        if opts.capture:
            s.snapshot("tab-labels")
        event("up", (dst[0], dst[1]+22))
        assert order(s) == [b, a, c]
        rest(s)
        if opts.capture:
            s.snapshot("tab-landed")
        print("PASS sub-slot pointer tracking, rigid filename and buttons, eased neighbor motion and landing", flush=True)
        assert shown() == order(s) == [b, a, c]
        native_drag()
        assert s.source() == "Notes" and chrome(s)["preview_owner"] == main
        src, dst = map(point, reversed(hits(s)[:2]))
        event("down", src)
        event("move", dst)
        rest(s)
        assert shown() == original
        event("up", (dst[0], 110))
        assert shown() == order(s) == [b, a, c]
        event("down", src)
        event("move", dst)
        event("up", dst)
        rest(s)
        assert shown() == order(s) == original
        assert s.source() == "Notes" and chrome(s)["preview_owner"] == main
        for part in ("pin", "close"):
            native_drag(part)
            src, dst = map(point, hits(s, part)[:2])
            event("down", dst)
            event("move", (dst[0]-22, dst[1]))
            assert abs(point(hits(s, part)[1])[0] - dst[0]+22) <= 1
            event("move", src)
            rest(s)
            assert shown() == [b, a, c] and order(s) == original
            if opts.capture:
                s.snapshot("tabs-" + part + "-drag")
            # A promoted gesture can never turn back into a click.
            event("move", dst)
            event("up", dst)
            rest(s)
            assert shown() == order(s) == original and chrome(s)["preview_owner"] == main
            assert not any(t["pinned"] for t in chrome(s)["tabs"])
            event("down", dst)
            event("move", src)
            event("up", src)
            rest(s)
            assert shown() == order(s) == [b, a, c] and chrome(s)["preview_owner"] == main
            first, second = map(point, hits(s, part)[:2])
            event("down", first)
            event("move", second)
            event("up", second)
            rest(s)
            assert shown() == order(s) == original and chrome(s)["preview_owner"] == main
            assert not any(t["pinned"] for t in chrome(s)["tabs"])
            event("down", dst)
            event("move", src)
            s.key("escape")
            event("up", dst)
            rest(s)
            assert shown() == order(s) == original and chrome(s)["preview_owner"] == main
            for delta in [8, 14]:
                event("down", dst)
                event("move", (dst[0], dst[1]+delta))
                event("up", dst)
                assert shown() == order(s) == original and chrome(s)["preview_owner"] == main
        s.post("window", "click", "editor", *point(hits(s, "pin")[1]))
        assert chrome(s)["tabs"][1]["pinned"]
        s.post("window", "click", "editor", *point(hits(s, "close")[1]))
        assert order(s) == [a, c] and s.source() == "Notes"
        print("PASS eye and close drags in both directions, return-to-origin, Escape, vertical movement and fresh clicks", flush=True)
        print("PASS host filename drags, stable unequal widths, vertical slack, cancellation and preview identity", flush=True)


def check_preview(s, renderer, owner, pages):
    # A green eye alone doesn't prove the renderer followed the handoff.
    def ready():
        state = s.post("state")
        paper = state["documentPreview"]
        return (state["chrome"]["preview_owner"] == paper["owner"] == owner
                and paper["count"] == pages and paper["painted"] and not paper["cached"]
                and paper["renderer"] == renderer)

    wait_for(f"{renderer} renders {pages} pages for tab {owner}", ready, timeout=30)


def titles(opts):
    a = "alpha/sections/chapter/main.typ"
    b = "beta/sections/chapter/main.typ"
    long = "Book notes *revision* — the complete account of the experiment, with appendices.typ"
    files = {b: "= Beta\n#pagebreak()\nAnother page", long: "= Appendix\n", "notes.txt": "Notes"}
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with workspace(a, "= Alpha\n", opts, files, PREFS) as s:
        root = s.path.parents[3]
        s.post("resize", 1720, 760)
        s.renderer(renderer)
        s.post("open", str(root / b))
        first, second = chrome(s)["tabs"]
        assert [first["title"], second["title"]] == [a, b] and order(s) == ["main.typ"] * 2
        check_preview(s, renderer, first["owner"], 1)

        def hover(cell, name, folder=""):
            s.post("window", "move", "editor", *point(cell))
            wait_for(f"hover {name}", lambda: s.post("tooltip")["card"] is not None)
            card = s.post("tooltip")["card"]
            assert (card["kind"], card["title"], card["text"]) == ("Filename", folder, name), card
            assert s.post("hover", *point(cell))["hint"] == name

        hover(hits(s)[0], "main.typ", str(Path(a).parent))
        if opts.capture:
            s.snapshot("duplicate-titles")
        assert not s.post("hover", *point(hits(s, "pin")[0]))["hint"]
        assert s.post("tooltip")["card"] is None
        s.post("resize", 820, 680)
        s.button("tabs.list")
        wait_for("All tabs with matching names", lambda: s.menu_open("All tabs"))
        if opts.capture:
            s.snapshot("duplicate-menu")
        s.button(a)
        wait_for("first main.typ selected by suffix", lambda: s.post("state")["owner"] == first["owner"])
        s.post("resize", 1720, 760)
        s.post("window", "click", "editor", *point(hits(s)[1]))
        wait_for("second main.typ focused", lambda: s.post("state")["owner"] == second["owner"])
        # A queued hover for Alpha must not reappear over Beta after close.
        s.post("hover", *point(hits(s)[0]))
        assert s.post("tooltip")["pending"]
        s.post("window", "click", "editor", *point(hits(s, "close")[0]))
        check_preview(s, renderer, second["owner"], 2)
        assert s.source() == files[b] and chrome(s)["tabs"][0]["title"] == "main.typ"
        assert not s.post("tooltip")["pending"] and s.post("tooltip")["card"] is None
        if opts.capture:
            s.snapshot("preview-handoff")
        s.trigger("tabs.reopen")
        wait_for("restored duplicate", lambda: len(order(s)) == 2)
        s.trigger("tabs.use_for_preview")
        check_preview(s, renderer, chrome(s)["tabs"][1]["owner"], 1)
        s.key("cmd+w")
        check_preview(s, renderer, second["owner"], 2)
        print("PASS background and active close update rendered owner, page count and surviving title", flush=True)

        s.post("open", str(root / long))
        hover(hits(s)[1], long)
        if opts.capture:
            s.snapshot("long-title")
        s.key("cmd+w")
        s.trigger("view.split_right")
        s.post("open", str(root / a))
        group = next(c for c in s.post("controls")["controls"]
                     if c["name"].startswith("group.tab.") and Path(c["hint"]).resolve() == root / a)
        hover(group, "main.typ", str(Path(a).parent))
        if opts.capture:
            s.snapshot("group-title")
        s.trigger("view.join_editors")
        s.post("open", str(root / "notes.txt"))
        for count in [1, 0]:
            s.post("window", "click", "editor", *point(hits(s, "close")[0]))
            wait_for("source retired", lambda: len(hits(s, "pin")) == count)
            if count:
                check_preview(s, renderer, chrome(s)["tabs"][0]["owner"], 1)
        state = s.post("state")
        assert state["chrome"]["preview_owner"] == 0 and not state["documentPreview"]["painted"]
        assert s.source() == "Notes"
        print("PASS full filename, split title hover, cancellation and last preview clearing", flush=True)


def file_menu(opts):
    from explorer import menu as explorer_menu

    short = "Chapters/Methods/main.typ"
    long = "Supplementary materials/Research correspondence/Editorial/Appendix/main.typ"
    files = {"Workspace/" + short: "= Methods", "Workspace/" + long: "= Appendix", "other.txt": "Elsewhere"}
    with workspace("Workspace/start.typ", "= Start", opts, files, PREFS) as s:
        root = s.path.parent
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("resize", 1720, 800)

        def commands():
            assert s.menu_open("File actions")
            return [h["name"] for h in s.post("controls")["controls"] if h["name"].startswith("context.tree.")]

        explorer_menu(s, "start.typ")
        expected = commands()
        assert "context.tree.open" in expected and "context.tree.window" in expected
        expected.remove("context.tree.open")
        s.key("escape")
        for path in [short, long]:
            s.post("open", str(root / path))
        active = chrome(s)["preview_owner"]
        s.post("window", "click", "editor", *point(hits(s)[1]), "right")
        assert commands() == expected and s.source() == "= Appendix"
        if opts.capture:
            s.snapshot("tab-file-menu")
        s.button("context.tree.copy_relative")
        assert s.post("clipboard")["clipboard"] == short and chrome(s)["preview_owner"] == active
        s.post("context", *point(hits(s)[2]))
        assert commands() == expected
        if opts.capture:
            s.snapshot("tab-long-path")
        s.button("context.tree.copy_path")
        assert Path(s.post("clipboard")["clipboard"]).resolve() == (root / long).resolve()
        s.post("context", *point(hits(s)[1]))
        s.key("escape")
        assert not s.menu_open("File actions") and s.source() == "= Appendix"
        s.post("context", *point(hits(s)[1]))
        s.button("context.tree.duplicate")
        wait_for("copy of inactive file", lambda: s.focused("main copy.typ"))
        assert (root / short).with_name("main copy.typ").read_text() == "= Methods"
        assert not (root / long).with_name("main copy.typ").exists()
        s.post("open", str(root.parent / "other.txt"))
        s.post("context", *point(hits(s)[-1]))
        rows = commands()
        assert "context.tree.copy_path" in rows and "context.tree.trash" not in rows
        s.button("context.tree.copy_name")
        assert s.post("clipboard")["clipboard"] == "other.txt"
        s.key("cmd+n")
        wait_for("untitled tab", lambda: s.focused("Untitled-"))
        s.post("context", *point(hits(s)[-1]))
        assert not commands() and "context.tabs.rename" in s.controls()
        s.button("context.tabs.close")
        assert s.source() == "Elsewhere"
        print("PASS tab menu omits only Open from Explorer, targets the clicked duplicate and protects external and untitled files", flush=True)


def actions(opts):
    with workspace("First.typ", "= First\n", opts, {"Second.typ": "= Second\n", "notes.txt": "Notes\n"}, PREFS) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("resize", 1560, 730)
        main = chrome(s)["preview_owner"]
        for file in ("Second.typ", "notes.txt"):
            s.post("open", str(s.path.parent / file))
            assert chrome(s)["preview_owner"] == main
        assert len(hits(s, "pin")) == 2
        for _ in range(2):
            s.post("click", *point(hits(s, "pin")[1]))
            assert chrome(s)["tabs"][1]["pinned"] and chrome(s)["preview_owner"] == chrome(s)["tabs"][1]["owner"]
        s.trigger("preview.unpin")
        assert chrome(s)["preview_owner"] == 0
        s.post("click", *point(hits(s, "pin")[0]))
        assert s.source() == "Notes\n" and chrome(s)["preview_owner"] == main
        first = hits(s)[0]
        s.post("window", "click", "editor", *point(first), "middle")
        wait_for("hardware middle-button input", lambda: len(order(s)) == 2)
        assert s.source() == "Notes\n" and chrome(s)["preview_owner"] == chrome(s)["tabs"][0]["owner"]
        check_preview(s, "Tinymist" if opts.interactive else "PDFium", chrome(s)["tabs"][0]["owner"], 1)
        s.trigger("tabs.reopen")
        wait_for("reopened file", lambda: s.focused("First.typ"))
        assert s.source() == "= First\n" and chrome(s)["preview_owner"] != main
        tab = hits(s)[1]
        for _ in range(2):
            s.post("click", *point(tab))
        wait_for("double click rename", lambda: s.menu_open("Rename file"))
        s.key("cmd+a")
        s.post("text", "renamed.txt")
        s.key("enter")
        wait_for("renamed tab", lambda: s.focused("renamed.txt"))
        assert (s.path.parent / "renamed.txt").read_text() == s.source() == "Notes\n"
        assert not (s.path.parent / "notes.txt").exists()
        print("PASS automatic and explicit preview, follow active, middle close, fallback, reopen and double-click rename", flush=True)

        s.replace("Unsaved")
        count = len(order(s))
        s.post("click", *point(hits(s)[1]), "middle")
        s.button("Cancel")
        assert len(order(s)) == count and s.source() == "Unsaved"
        s.replace("Notes\n")
        s.key("cmd+n")
        wait_for("untitled tab", lambda: s.focused("Untitled-"))
        untitled = hits(s)[-1]
        for _ in range(2):
            s.post("click", *point(untitled))
        wait_for("untitled Save As", lambda: s.post("state")["modal"])
        assert s.focused("Save as")
        s.key("escape")
        s.key("cmd+w")
        assert len(order(s)) == count
        print("PASS dirty close cancellation and untitled Save As", flush=True)
        s.post("open", str(s.path.parent / "Second.typ"))
        s.trigger("tabs.use_for_preview")
        next_owner = next(t["owner"] for t in chrome(s)["tabs"] if t["name"] == "First.typ")
        s.post("save-as", str(s.path.parent / "second-copy.txt"))
        wait_for("new type", lambda: s.focused("second-copy.txt"))
        assert chrome(s)["preview_owner"] == next_owner and len(hits(s, "pin")) == 1
        s.post("open", str(s.path.parent / "First.typ"))
        s.trigger("file.rename")
        wait_for("Rename file", lambda: s.menu_open("Rename file"))
        s.key("cmd+a")
        s.post("text", "first.txt")
        s.key("enter")
        wait_for("no sources", lambda: s.focused("first.txt"))
        assert chrome(s)["preview_owner"] == 0 and not hits(s, "pin")
        s.post("open", str(s.path.parent / "Second.typ"))
        assert chrome(s)["preview_owner"] == s.post("state")["owner"]
        print("PASS Save As and rename repair invalid preview ownership, then adopt the next source", flush=True)


if __name__ == "__main__":
    args = configure(argparse.ArgumentParser())
    file_menu(args)
    titles(args)
    labels(args)
    many(args)
    actions(args)
