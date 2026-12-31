"""Full and compact diff interactions in an isolated repository through Blood UI."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import tempfile

from document import configure, opened, wait_for
from scenes import standalone, region
from scroll_tracks import drag, tracks
from sticky import units
from window_alignment import pixels

BASE = ("= Proof notes\n\nAlpha / original 🍎\nBeta / keep\nGamma / first line\nDelta / second line\n\n"
        "== Estimate\n\nThe operator norm is bounded.\n\n" + "".join(f"Term {i}.\n\n" for i in range(1100)))
NEW = (BASE.replace("Alpha / original 🍎", "Alpha / " + "revised " * 14 + "🍎")
       .replace("Gamma / first line\nDelta / second line\n", "").replace("Term 983.", "New sentence here.\nTerm 983."))
PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "floating_status_history": False}


def status(s):
    v = s.post("wait", "git", 12000)["git"]
    assert not v["error"], v
    return v


@contextmanager
def repository(opts, original=BASE, edited=NEW, prefs=PROFILE, filename="Change.typ"):
    with tempfile.TemporaryDirectory(prefix="ttt diff ") as base:
        root = Path(base).resolve()
        path = root / filename
        path.write_text(original)
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_CEILING_DIRECTORIES=str(root.parent),
                   GIT_TERMINAL_PROMPT="0")
        def git(*args):
            return subprocess.check_output(["git", *args], cwd=root, env=env, timeout=10)
        git("init", "--initial-branch=main")
        git("add", filename)
        git("-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-m", "Base")
        path.write_text(edited)
        (root / "prefs").mkdir()
        (root / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(prefs)}))
        theme = "ocean-light" if opts.interactive else "forest-dark"
        with opened(path, opts, root, extra=("--ui-theme", theme), env=env) as s:
            if path.suffix == ".typ":
                s.renderer("Tinymist" if opts.interactive else "PDFium")
            assert status(s)["hunks"], "No git markers"
            yield s, git, theme


def panel(s):
    return s.post("chunk")["chunk"]


def point(s, key):
    h = s.controls()[key]
    return h["x"], h["y"]


def click(s, key):
    s.post("window", "click", "editor", *point(s, key))


def diff(s):
    d = s.post("comparison")["comparison"]
    assert d and d["count"] == d["totalLeft"] and d["scroll"] == d["scrollLeft"]
    assert len(d["left"]) == len(d["right"]) < 90
    return d


def check_alignment(d):
    for side, number in (("left", 4), ("left", 8)):
        other = 4 if number == 4 else 6
        at = next(i for i, r in enumerate(d[side]) if r["line"] == number and not r["pad"])
        assert d["right"][at]["line"] == other and not d["right"][at]["pad"]
    assert any(r["pad"] for r in d["left"]) and any(r["pad"] for r in d["right"])
    assert [r["kind"] for r in d["bands"]] == ["modified", "deleted", "added"]


def click_band(s, i):
    v = diff(s)
    x, _ = point(s, "diff.overview")
    s.post("click", x, v["bands"][i]["y"])


def aligned(opts):
    with repository(opts) as (s, _, _):
        s.trigger("git.compare")
        wait_for("comparison", lambda: s.post("comparison")["comparison"])
        d = diff(s)
        check_alignment(d)
        assert d["count"] > 2200
        if opts.capture:
            s.snapshot("aligned")
        # No alignment rebuilds for motion through a long mixed document.
        for key in ["comparison", "source"] * 3:
            s.post("wheel", 0, 4500, *point(s, key))
            q = diff(s)
            assert q["layouts"] == d["layouts"] and q["first"] > 100
        click_band(s, 2)
        assert s.selection()[0] == units(NEW[:NEW.index("New sentence here.")]), s.selection()
        q = diff(s)
        assert q["layouts"] == d["layouts"] and q["first"] > 1800
        row = next(i for i, r in enumerate(q["right"]) if r["changed"])
        assert q["left"][row]["pad"]
        if opts.capture:
            s.snapshot("overview-jump")
        click_band(s, 0)
        assert s.selection() == [units(NEW[:NEW.index("Alpha")]), 0]
        for size in [(1180, 700), (1440, 820), (1200, 760)]:
            s.post("resize", *size)
            check_alignment(diff(s))
        bar = s.controls()["split.compare"]
        before = diff(s)["layouts"]
        s.post("drag", bar["x"], bar["y"], bar["x"] + 57, bar["y"])
        assert diff(s)["layouts"] > before
        check_alignment(diff(s))
        s.select(units(NEW[:NEW.index("Beta")]))
        s.key("down")
        assert s.selection() == [units(NEW[:NEW.index("Beta") + len("Beta / keep\n")]), 0]
        s.key("up")
        assert s.selection() == [units(NEW[:NEW.index("Beta")]), 0]
        source_selection = s.selection()
        h = s.controls()["comparison"]
        v = diff(s)
        x = h["x"] - h["width"] / 2 + v["leftGutter"]
        # A narrow right pane can wrap the heading and insert a spacer on the left.
        row = next(i for i, r in enumerate(v["left"]) if r["line"] == 3 and not r["pad"] and not r["wrapped"])
        assert v["left"][row]["offset"] == units(BASE[:BASE.index("Alpha")])
        y = h["y"] - h["height"] / 2 + (row + 0.5) * v["lineHeight"]
        s.post("drag", x, y, x + 62, y)
        assert s.post("state")["pane"] == "comparison"
        s.key("cmd+c")
        copied = s.post("clipboard")["clipboard"]
        assert copied.startswith("Alpha") and copied in BASE, copied
        s.key("cmd+a")
        s.key("cmd+c")
        assert s.post("clipboard")["clipboard"] == BASE
        for command in ["cmd+x", "cmd+v", "backspace", "delete", "return"]:
            s.key(command)
        s.post("text", "ignore me")
        s.post("preedit", "字")
        s.post("commit", "字")
        assert s.source() == NEW and s.selection() == source_selection
        s.key("tab")
        assert s.post("state")["pane"] == "source"
        s.post("text", "New ")
        assert s.source() == NEW.replace("Beta", "New Beta")
        assert diff(s)["bands"]
        s.key("cmd+z")
        assert s.source() == NEW
        check_alignment(diff(s))
        s.key("escape")
        assert not s.post("comparison")["comparison"] and not status(s)["comparing"]
        assert s.path.read_text() == NEW
        s.trigger("git.compare")
        check_alignment(diff(s))
        s.button("compare.close")
        assert not s.post("comparison")["comparison"]
    print("PASS paired wraps, deletion and addition gaps, overview jumps, resize, keyboard, left copy, live edit and undo", flush=True)


def inline(opts):
    with repository(opts) as (s, git, theme):
        s.trigger("view.code")
        click(s, "git.marker.0")
        m = panel(s)
        assert m and m["index"] == 0 and not m["split"] and m["count"] == 3
        assert not s.post("state")["modal"] and not s.post("state")["compare"]
        if opts.capture:
            driven = s.post("snapshot")
            named = dict(driven, path=standalone(opts, theme, "git-chunk", s.path))
            print("Capture chunk", driven["path"], flush=True)
            print("Capture chunk-CLI", named["path"], flush=True)
            assert region(pixels(opts.binary, driven), m["bounds"]) == region(pixels(opts.binary, named), m["bounds"])
        click(s, "chunk.layout")
        assert panel(s)["split"]
        if opts.capture:
            s.snapshot("split-chunk")
        tickets = {m["ticket"]}
        for index in (1, 2, 0, 1):
            click(s, "chunk.next")
            c = panel(s)
            assert c["index"] == index and c["ticket"] not in tickets
            tickets.add(c["ticket"])
        s.key("left")
        assert panel(s)["index"] == 0
        # The release belongs to the old panel. It must never affect the next one.
        x, y = point(s, "chunk.revert")
        s.post("pointer", "down", x, y)
        s.key("right")
        s.post("pointer", "up", x, y)
        assert panel(s)["index"] == 1 and s.source() == NEW
        s.key("escape")
        assert not panel(s) and s.source() == NEW
        click(s, "git.marker.0")
        s.post("window", "deactivate")
        s.post("window", "activate")
        assert not panel(s)
        click(s, "git.marker.0")
        body = s.controls()["source"]
        s.post("click", body["x"], body["y"])
        assert not panel(s) and s.selection() != [units(NEW[:NEW.index("Alpha")]), 0]
        s.select(0)
        click(s, "git.marker.0")
        click(s, "chunk.stage")
        staged = status(s)
        assert staged["staged"] == [s.path.name] and not panel(s), (staged, panel(s), s.post("state")["chrome"]["status"])
        assert git("show", ":Change.typ").decode() == BASE.replace("Alpha / original 🍎", "Alpha / " + "revised " * 14 + "🍎")
        assert s.path.read_text() == NEW and s.source() == NEW
        click(s, "git.marker.0")
        click(s, "chunk.unstage")
        assert not status(s)["staged"] and git("show", ":Change.typ").decode() == BASE
        click(s, "git.marker.1")
        assert panel(s)["kind"] == "Removed"
        click(s, "chunk.revert")
        assert "Gamma / first line" in s.source() and len(status(s)["hunks"]) == 2
        s.key("cmd+z")
        assert s.source() == NEW and len(status(s)["hunks"]) == 3
        click(s, "git.marker.0")
        s.key("return")
        assert not panel(s) and diff(s)["git"]
        s.key("escape")
        assert s.path.read_text() == NEW
    print("PASS Git markers, native input, inline review, navigation, stale release, blur, outside clicks and index actions",
          flush=True)


def scrolling(opts):
    base = "= Title\n\n" + "".join(f"Original {i}.\n" for i in range(70))
    new = base.replace("Original", "Revised")
    with repository(opts, base, new, dict(PROFILE, git_diff_style="SideBySide")) as (s, _, _):
        s.button("git.marker.0")
        v = panel(s)
        assert v["split"] and v["rows"] > v["visible"] and v["first"] == 0
        x, y = point(s, "chunk.surface")
        s.post("window", "wheel", "editor", x, y, 0, 0.25)
        assert panel(s)["first"] == 0 and abs(panel(s)["top"] - .25) < .01
        s.post("window", "wheel", "editor", x, y, 0, 1.25, 15)
        assert panel(s)["first"] == 1 and abs(panel(s)["top"] - 19) < .01
        s.post("window", "wheel", "editor", x, y, 0, -8.75)
        assert panel(s)["first"] == 0 and abs(panel(s)["top"] - 10.25) < .01
        if opts.capture:
            print("Capture", "chunk-fraction", s.post("snapshot")["path"], flush=True)
        rail, = tracks(s)
        drag(s, rail, .04, .99)
        end = panel(s)
        assert end["first"] >= v["rows"] - v["visible"] - 1 and end["ticket"] == v["ticket"], end
        drag(s, rail, .96, .01)
        assert panel(s)["top"] == 0 and s.source() == new
        s.post("wheel", 0, 450, *point(s, "chunk.surface"))
        assert panel(s)["first"] > 5
        s.post("resize", 640, 480)
        assert not panel(s)["split"]
        s.post("resize", 1150, 680)
        assert panel(s)["split"]
        s.key("escape")
        s.button("git.marker.0")
        s.post("text", "New ")
        assert not panel(s) and s.source() == new.replace("Revised 0.", "New Revised 0.")
        s.key("cmd+z")
        assert s.source() == new
    print("PASS large Git review, saved layout, scrolling, narrow fallback and edit cancellation", flush=True)


def projected(opts):
    from mitex import ALL, BUTTON, display
    before = ALL + "Example #mi(\x60\\alpha\x60)\nEnd.\n"
    after = before.replace("alpha", "beta")
    with repository(opts, before, after, dict(PROFILE, mitex_auto_enable=True)) as (s, git, _):
        s.trigger("git.compare")
        wait_for("comparison", lambda: s.post("comparison")["comparison"])
        for tex in (True, False, True):
            old = ALL + "Example $\\alpha$\nEnd.\n" if tex else before
            assert display(s) == old.replace("alpha", "beta"), display(s)
            d = diff(s)
            assert [b["kind"] for b in d["bands"]] == ["modified"], d["bands"]
            click(s, "comparison")
            s.key("cmd+a")
            s.key("cmd+c")
            assert s.post("clipboard")["clipboard"] == old, s.post("clipboard")
            s.key("tab")
            if opts.capture and tex:
                s.snapshot("git-mitex")
            s.trigger(BUTTON)
        assert s.path.read_text() == after and git("show", ":Change.typ").decode() == before
    print("PASS matching MiTeX projections, switching modes and unchanged Git bytes", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    projected(options)
    inline(options)
    scrolling(options)
    aligned(options)
