"""Per-section filters, deep file catalog and filtered TeX coordinates."""
import argparse
from document import configure, wait_for, workspace
from explorer import target
from shelves import drag
from tex_hints import SOURCE, FILES, PROFILE, inline, maximize

OUTLINE = "= First\n\n== Deep\n\n= Last\n\n#let surface = 1\n"
FILES_PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}


def items(s, prefix="explore"):
    return [c["hint"] for c in s.post("controls")["controls"] if c["name"].startswith(prefix)]


def clipping(opts):
    files = {f"file{n}.tex": str(n) for n in range(12)}
    with workspace("Draft.typ", OUTLINE, opts, files, FILES_PROFILE, extra=("--ui-theme", "forest-dark")) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("resize", 1200, 770)
        head = s.controls()["shelf.0"]
        grip = s.controls()["rail.resize.0"]
        start = head["y"] + head["height"]/2
        assert grip["height"] >= 8 and grip["width"] > 180
        # Resize away from the center. Six full rows and part of the next.
        left = dict(grip, x=grip["x"] - 76)
        bottom = start + 6*19 + 13
        drag(s, left, dict(left, y=bottom + grip["height"]/2))
        def entries():
            return [c for c in s.post("controls")["controls"]
                    if c["name"] == "explore" and start <= c["y"] < bottom]
        rows = entries()
        assert len(rows) == 7 and [r["height"] for r in rows] == [19]*6 + [13], rows
        last = rows[-1]
        assert last["y"] + last["height"]/2 == bottom
        assert s.controls()["rail.resize.0"]["y"] == bottom + grip["height"]/2
        if opts.capture:
            s.snapshot("partial-row")
        bar = s.controls()["split.sidebar"]
        s.post("window", "move", "editor", bar["x"], bar["y"])
        if opts.capture:
            s.snapshot("divider-hover")
        s.post("window", "down", "editor", bar["x"], bar["y"])
        s.post("window", "move", "editor", bar["x"]+43, bar["y"])
        if opts.capture:
            s.snapshot("divider-held")
        s.post("window", "up", "editor", bar["x"]+43, bar["y"])
        assert s.controls()["split.sidebar"]["x"] == bar["x"]+43
        s.post("wheel", 0, 5000, last["x"], last["y"])
        assert entries()[-1]["height"] == 19
        s.post("wheel", 0, -5000, last["x"], last["y"])
        assert entries()[-1]["hint"] == last["hint"]
        s.post("window", "click", "editor", last["x"], bottom-1)
        wait_for("open the partial row", lambda: s.focused(last["hint"]))
        print("PASS partial rows keep their visible hit area, scrolling to the final full row and dragging from either axis", flush=True)


def cold(opts):
    files = {"drafts/May/Norway.typ": "= River", "drafts/May/Peak.typ": "= Peak", "drafts/June/Notes.txt": "Notes",
             "loose.txt": "Ready", ".tiptoptyp/private.txt": "Private", "notes/Σ.txt": "Greek"}
    with workspace("Outline.typ", OUTLINE, opts, files, FILES_PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        assert not target(s, "Norway.typ")
        assert {c for c in s.controls() if c.startswith("rail.find.")} == {f"rail.find.{n}" for n in [0, 2, 3, 4, 5, 6, 7]}
        s.key("cmd+alt+e")
        s.post("text", "Nor")
        s.key("escape")
        s.key("cmd+alt+e")
        s.post("text", "may/NORWAY")
        wait_for("deep matches", lambda: target(s, "Norway.typ"))
        assert items(s)[:3] == ["drafts", "May", "Norway.typ"] and "Peak.typ" not in items(s)
        s.button("rail.find.2")
        s.post("text", "dee")
        assert "Deep" in items(s) and "First" not in items(s) and "Norway.typ" in items(s)
        if opts.capture:
            s.snapshot("two filters")
        s.key("enter")
        wait_for("heading", lambda: s.selection() == [OUTLINE.index("== Deep"), 0])
        assert "First" in items(s) and "Norway.typ" in items(s)
        s.button("rail.find.4")
        s.post("text", "surfa")
        assert "surface" in items(s)
        s.button("rail.clear.0")
        assert not target(s, "May") and target(s, "loose.txt")
        assert "rail.clear.4" in s.controls() and "rail.clear.0" not in s.controls()
        s.post("text", "private.txt")
        s.key("cmd+a")
        s.post("text", "σ.txt")
        wait_for("Unicode-insensitive file matching", lambda: "Σ.txt" in items(s))
        assert "private.txt" not in items(s) and "Norway.typ" not in items(s)
        s.key("cmd+a")
        s.post("text", "missing-404")
        s.key("enter")
        assert s.source() == OUTLINE
        s.key("cmd+a")
        s.post("text", "Norway")
        assert target(s, "Norway.typ")
        s.key("enter")
        wait_for("first direct match", lambda: s.focused("Norway.typ"))
        assert s.source() == "= River" and s.path.read_text() == OUTLINE
        print("PASS simultaneous filters, ancestor retention, clear, Escape, Unicode and Enter skips ancestors", flush=True)


def scroll(opts):
    files = {f"leaf/row-{n:02}.txt": str(n) for n in range(60)}
    with workspace("Scroll.typ", OUTLINE, opts, files, FILES_PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.button("rail.find.0")
        s.post("text", "row-")
        wait_for("descendants", lambda: "row-00.txt" in items(s))
        row = target(s, "row-00.txt")
        s.post("wheel", 0, 9000, row["x"], row["y"])
        at_end = items(s)
        assert "row-59.txt" in at_end and "row-58.txt" in at_end and "row-00.txt" not in at_end, at_end
        s.post("wheel", 0, 60, row["x"], row["y"])
        assert items(s) == at_end
        s.post("wheel", 0, -9000, row["x"], row["y"])
        assert "row-00.txt" in items(s)
        s.key("cmd+a")
        s.post("text", "newly-written")
        latest = s.path.parent / "leaf/newly-written.txt"
        latest.write_text("new")
        assert not target(s, latest.name)
        s.trigger("workspace.refresh")
        wait_for("new inventory", lambda: target(s, latest.name))
        s.key("escape")
        assert not target(s, latest.name)
        s.key("cmd+alt+e")
        s.post("text", "Scroll.typ")
        s.key("enter")
        assert "rail.clear.0" not in s.controls() and s.source() == OUTLINE
        print("PASS bounded scroll, manual refresh, collapsed folders restored and immediate visible match", flush=True)


def sections(opts):
    body = "".join(f"= Heading {n}\n\n" for n in range(60))
    with workspace("Sections.typ", body, opts, profile=FILES_PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.button("shelf.2")
        s.button("shelf.2")
        s.key("cmd+f")
        assert "rail.search" in s.controls() and "find.query" not in s.controls()
        s.post("text", "Heading 4")
        before = s.selection()
        s.key("down")
        s.key("down")
        assert s.selection() == before, s.selection()
        s.key("enter")
        wait_for("chosen header", lambda: s.selection()[0] == body.index("= Heading 40"))
        s.button("rail.find.2")
        row = target(s, "Heading 0")
        s.post("wheel", 0, 9000, row["x"], row["y"])
        assert "Heading 59" in items(s) and "Heading 58" in items(s)
        for _ in range(6):
            assert "Heading 59" in items(s) and "rail.search" in s.controls()
        s.key("escape")

        def y(control):
            return s.controls()[control]["y"]

        start = s.controls()["rail.resize.1"]
        files = y("rail.resize.0")
        end = dict(start, y=start["y"] + 65)
        drag(s, start, end, lambda: s.key("escape"))
        assert abs(y("rail.resize.1") - start["y"]) <= 1
        drag(s, start, end)
        assert abs(y("rail.resize.1") - end["y"]) <= 1
        assert abs(y("rail.resize.0") - files) <= 1
        drag(s, s.controls()["shelf.2"], s.controls()["shelf.0"])
        start = s.controls()["rail.resize.2"]
        end = dict(start, y=start["y"] - 30)
        drag(s, start, end)
        assert abs(y("rail.resize.2") - end["y"]) <= 1
        if opts.capture:
            s.snapshot("rebalanced")
        s.post("resize", 650, 420)
        assert all(0 < s.controls()[f"shelf.{n}"]["y"] < 420 for n in range(10))
        assert s.source() == s.path.read_text() == body
        print("PASS focused Cmd-F, arrow navigation, sticky field, Contents scroll, cancel and resize after reorder", flush=True)


def tex(opts):
    with workspace("reference-hover.tex", SOURCE, opts, files=FILES, profile=PROFILE) as s:
        s.key("cmd+alt+p")
        s.renderer("PDFium")
        wait_for("compiled numbers", lambda: inline(s), 20)
        maximize(s, "Labels")
        s.button("rail.find.6")
        s.post("text", "1.1")
        assert "eq:visible" in items(s, "tex.label.") and "eq:hidden" not in items(s, "tex.label.")
        if opts.capture:
            s.snapshot("number filter")
        s.key("escape")
        maximize(s, "Labels")
        s.button("rail.find.7")
        s.post("text", "=eq:visible")
        refs = items(s, "tex.reference.")
        assert len(refs) == 2 and all("eq:visible" in r for r in refs), refs
        s.key("enter")
        wait_for("first filtered reference", lambda: s.selection()[0] >= SOURCE.index(r"\eqref"))
        assert s.source() == SOURCE
        print("PASS Mathtools displayed number filter and exact label references with navigation", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    clipping(opts)
    cold(opts)
    scroll(opts)
    sections(opts)
    if not opts.interactive:
        tex(opts)
