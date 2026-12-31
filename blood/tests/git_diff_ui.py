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


def touch_change(s, number, edge=.5):
    # Place the top of the actual editor thumb on the overview mark.
    tick = s.controls()[f"git.map.{number}"]
    x, top, width, height = s.post("editor")["scrollThumb"]
    goal = tick["y"] + (edge - .5) * tick["height"]
    x += width / 2
    s.post("drag", x, top + height / 2, x, goal + height / 2)
    editor = s.post("editor")
    assert abs(editor["scrollThumb"][1] - goal) < .1, (goal, editor)
    assert f"git.marker.{number}" in s.controls(), (number, tick, editor)
    return s.controls()[f"git.marker.{number}"]


def change_ink(image, tick, gutter, channel):
    data, width, _, scale = image

    def sample(h):
        x = int(h["x"] * scale)
        y = int((h["y"] - h["height"] / 2 + 2 if h is gutter and channel == 0 else h["y"]) * scale)
        i = 4 * (width * y + x)
        return list(data[i:i + 3])

    a, b = sample(tick), sample(gutter)
    assert a == b and a[channel] > max(v for i, v in enumerate(a) if i != channel) + 15, (tick, gutter, a, b)


def gutter(opts):
    source = "".join(f"Observation {i:03} at time t.\n" for i in range(190))
    edited = (source.replace("Observation 004", "Initial value")
              .replace("Observation 005", "Final value")
              .replace("Observation 006", "Time interval")
              .replace("Observation 080", "A new measurement.\nSecond measurement.\nObservation 080")
              .replace("Observation 148 at time t.\n", ""))
    with repository(opts, source, edited) as (s, git, _):
        s.post("resize", 1190, 690)
        line = s.post("editor")["lineHeight"]
        marker = s.controls()["git.marker.0"]
        assert marker["height"] == line * 3
        x, y = marker["x"], marker["y"]
        if opts.capture:
            snap = s.post("snapshot")
            print("Capture", "git-map", snap["path"], flush=True)
            change_ink(pixels(opts.binary, snap), s.controls()["git.map.0"], marker, 2)
        for delta in (1, 0, -1):
            s.post("window", "click", "editor", x, y + line * delta)
            assert panel(s)["index"] == 0 and not s.post("state")["modal"]
            if opts.capture and delta == 1:
                s.snapshot("gutter-review")
            s.key("escape")
        control = s.controls()["source"]
        s.post("window", "wheel", "editor", control["x"], control["y"], 0, 5.5 * line)
        remaining = s.controls()["git.marker.0"]
        assert abs(remaining["height"] - 1.5 * line) < .01, remaining
        click(s, "git.marker.0")
        assert panel(s)["index"] == 0
        s.key("escape")
        for i in (1, 2):
            prior = s.selection()
            hit = touch_change(s, i)
            assert prior == s.selection() and not panel(s)
            if opts.capture:
                snap = s.post("snapshot")
                print("Capture", "git-map-" + ("added" if i == 1 else "deleted"), snap["path"], flush=True)
                change_ink(pixels(opts.binary, snap), s.controls()[f"git.map.{i}"], hit, 2 - i)
            click(s, f"git.marker.{i}")
            assert panel(s)["index"] == i
            s.key("escape")
        for i, text in [(0, "Initial value"), (1, "A new measurement"), (2, "Observation 149")]:
            click(s, f"git.map.{i}")
            assert s.selection() == [units(edited[:edited.index(text)]), 0]
            assert f"git.marker.{i}" in s.controls() and not panel(s)
        assert git("show", ":Change.typ").decode() == source and s.path.read_text() == s.source() == edited
    print("PASS complete gutter, clipped rows, exact change colors, thumb alignment, map navigation and untouched index")


def ranges(opts):
    lines = [f"Line {i:03} in the report.\n" for i in range(400)]
    lines[0] = "= Analysis\n"
    lines[1] = "== Heat flow\n"
    lines[38:40] = ["$ u(x)\n", "  = k x. $\n"]
    lines[100] = "= Further problems\n"
    lines[300] = "= Appendix\n"
    base = "".join(lines)
    lines[1] = "== Heat flow and diffusion\n"
    lines[7] = " ".join(["Longer calculation"] * 16) + "\n"
    lines[80] = "An extra observation.\n" + lines[80]
    lines[165] = ""
    lines[363] = "Another change.\n"
    lines[-1] = ""
    edited = "".join(lines)
    with repository(opts, base, edited) as (s, git, _):
        s.post("resize", 1280, 700)
        h = s.post("editor")["lineHeight"]
        run = s.controls()["git.marker.1"]
        assert run["height"] > 3 * h
        s.post("window", "click", "editor", run["x"], run["y"] + run["height"]/2 - 2)
        assert panel(s)["index"] == 1
        s.key("escape")
        wait_for("gutter fold and marker", lambda: "gutter.fold" in s.controls())
        run = s.controls()["git.marker.0"]
        fold = next(c for c in s.post("controls")["controls"] if c["name"] == "gutter.fold" and c["y"] == run["y"])
        assert run["x"] + run["width"]/2 <= fold["x"] - fold["width"]/2
        tick = s.controls()["git.map.2"]
        for edge in (.1, .9, .5):
            hit = touch_change(s, 2, edge)
            editor = s.post("editor")
            source = s.controls()["source"]
            pinned = editor["stickyRows"]
            assert [p["line"] for p in pinned] == [1, 2] and s.controls()["git.map.2"] == tick
            assert hit["y"] - hit["height"]/2 >= source["y"] - source["height"]/2 + 2*h - .1
        if opts.capture:
            s.snapshot("git-map-sticky")
        # The changed pinned heading also opens its own hunk.
        click(s, "git.marker.0")
        assert panel(s)["index"] == 0
        s.key("escape")
        s.select(0)
        previous = point(s, "git.map.3")[1]
        s.trigger("editor.toggle_fold")
        assert s.post("editor")["folds"][0]["lines"] == 100
        assert "git.marker.0" in s.controls() and "git.marker.2" not in s.controls()
        assert point(s, "git.map.3")[1] < previous
        touch_change(s, 3)
        if opts.capture:
            s.snapshot("git-map-folded")
        s.trigger("editor.expand_all")
        s.post("resize", 874, 600)
        touch_change(s, 2)
        assert s.post("editor")["sticky"] and not panel(s)
        s.trigger("editor.sticky_context")
        touch_change(s, 2)
        assert not s.post("editor")["sticky"] and s.source() == edited
        # The thumb stops one viewport before EOF. The final ticks live
        # alongside its tail, where they still expose their gutter marks.
        tick = s.controls()["git.map.5"]
        x, y, w, height = s.post("editor")["scrollThumb"]
        s.post("drag", x + w/2, y + height/2, x + w/2, tick["y"] + height/2)
        _, y, _, height = s.post("editor")["scrollThumb"]
        assert y < tick["y"] <= y + height
        click(s, "git.marker.5")
        assert panel(s)["index"] == 5 and panel(s)["kind"] == "Removed"
        s.key("escape")
        click(s, "git.map.5")
        assert s.selection() == [units(edited), 0]
        # A release after another marker generation must be inert.
        x, y = point(s, "git.map.2")
        s.post("pointer", "down", x, y)
        s.select(0)
        s.post("text", "New\n")
        status(s)
        before = s.selection()
        s.post("pointer", "up", x, y)
        assert s.selection() == before and not panel(s)
        s.key("cmd+z")
        assert s.source() == edited and git("show", ":Change.typ").decode() == base
    print("PASS wrapped and pinned hunk clicks, fold projection, resize, pinned toggle and stale map release")


def many_changes(opts):
    rows = [("= Section " if not i % 200 else "Measurement ") + str(i) + "\n" for i in range(12200)]
    base = "".join(rows)
    changed = list(range(12, len(rows)-5, 27))
    for i in changed:
        rows[i] = f"Interpolated {i}.\n"
    edited = "".join(rows)
    with repository(opts, base, edited, dict(PROFILE, english_grammar=False)) as (s, git, _):
        s.post("resize", 1280, 820)
        s.trigger("view.code")
        assert len(status(s)["hunks"]) == len(changed) == 452
        # The platform minimum grip is larger than one page on this file.
        for index in (1, 6, 23, len(changed) - 3, len(changed) // 2):
            for edge in (.1, .9, .5):
                touch_change(s, index, edge)
        if opts.capture:
            s.snapshot("git-map-long")
        click(s, f"git.marker.{index}")
        assert panel(s)["index"] == index and panel(s)["count"] == len(changed)
        click(s, "chunk.stage")
        assert status(s)["staged"] == [s.path.name]
        target = changed[index]
        staged = base.replace(f"Measurement {target}\n", rows[target])
        assert staged != base and git("show", ":Change.typ").decode() == staged
        click(s, f"git.marker.{index}")
        click(s, "chunk.unstage")
        assert not status(s)["staged"] and git("show", ":Change.typ").decode() == base
        assert s.source() == edited == s.path.read_text()
    print("PASS 452 individual hunks, minimum thumb, precise one-hunk staging and unstaging in a 12,200-line file")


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
    gutter(options)
    ranges(options)
    many_changes(options)
    scrolling(options)
    aligned(options)
