"""Exercise scrollbar press, drag, release and reversal in the rendered app."""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile
import time

from document import configure, opened, workspace, wait_for
from tex_hints import maximize


def tracks(s):
    return [c for c in s.post("controls")["controls"] if c["name"] == "scroll.track"]


def pulse(s, track, dy, count=24, target="editor"):
    s.post("window", "wheel", target, track["x"], track["y"], 0, dy, count)


def drag(s, track, start, end):
    top = track["y"] - track["height"] / 2
    s.post(
        "drag",
        track["x"],
        top + track["height"] * start,
        track["x"],
        top + track["height"] * end,
    )


def menu_and_browser(opts):
    names = {f"Unit-{i:03}.typ": "Text" for i in range(95)}
    source = "= Chapter\n" + "Words on a line.\n\n" * 180
    with workspace(
        "Read.typ",
        source,
        opts,
        names,
        {"ltex": {"enabled": False}},
        extra=("--ui-theme", "blood-dark"),
    ) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        rail, editor, preview = sorted(tracks(s), key=lambda c: c["x"])[:3]

        def files():
            return [c for c in s.post("controls")["controls"] if c["name"] == "explore"]

        row = files()[0]
        s.post("wheel", 0, 0.01, row["x"], row["y"])
        assert files()[0]["hint"] == row["hint"]
        s.post("wheel", 0, 7.5, row["x"], row["y"])
        partial = files()[0]
        assert (
            partial["hint"] == row["hint"]
            and abs(partial["height"] - row["height"] + 7.51) < 0.1
        ), (partial, row)
        s.post("wheel", 0, -10, rail["x"], rail["y"])
        assert files()[0]["height"] == row["height"]
        # Send bursts directly to the host without moving the pointer.
        # The last pointer remains in Files until the wheel brings its own origin.
        s.post("window", "move", "editor", row["x"], row["y"])
        selection = s.selection()
        pulse(s, editor, 4.125)
        assert abs(s.post("editor")["scroll"] - 99) < 0.01
        pulse(s, rail, 0.3125)
        assert abs(files()[0]["height"] - row["height"] + 7.5) < .1
        pulse(s, preview, 4.125)
        assert abs(s.post("geometry")["top"] - 99) < 0.1
        assert abs(s.post("editor")["scroll"] - 99) < 0.01
        pulse(s, editor, -4.125)
        pulse(s, rail, -0.3125)
        pulse(s, preview, -4.125)
        assert files()[0]["height"] == row["height"]
        assert s.post("editor")["scroll"] < 0.01 and s.post("geometry")["top"] < 1
        assert s.selection() == selection and s.source() == source
        for count in (0, 33):
            try:
                pulse(s, editor, 5, count)
            except RuntimeError as error:
                assert "valid point" in str(error), error
            else:
                raise AssertionError("Invalid wheel burst accepted")
        assert s.post("editor")["scroll"] < .01
        print("PASS precision bursts preserve position and distance across three panes")
        s.post("wheel", 0, 40, editor["x"] - 25, editor["y"], "notch")
        wait_for(
            "physical wheel settled",
            lambda: abs(s.post("editor")["scroll"] - 40) < 0.01,
        )
        s.post("wheel", 0, -40, editor["x"] - 25, editor["y"], "notch")
        wait_for("reverse wheel settled", lambda: s.post("editor")["scroll"] < 0.01)
        drag(s, preview, 0.01, 0.67)
        wait_for("preview scrolled", lambda: s.post("geometry")["top"] > 40)
        drag(s, preview, 0.67, 0.01)
        wait_for("preview returned", lambda: s.post("geometry")["top"] < 1)
        print(
            "PASS pixel scrolling with clipped rows, notch retargeting, and docked preview scrub"
        )
        s.trigger("window.theme")
        menu = lambda: s.post("menu")["menu"]
        (track,) = tracks(s)
        assert menu()["first"] == 0
        pulse(s, track, 4)
        assert menu()["first"] > 0
        pulse(s, track, -4)
        assert menu()["first"] == 0
        drag(s, track, 0.01, 0.80)
        assert menu()["first"] > 0
        if opts.capture:
            s.snapshot("Window themes - scrolled")
        drag(s, track, 0.80, 0.0)
        assert menu()["first"] == 0
        s.post("text", "Ocean")
        assert menu()["count"] == 2 and not tracks(s)
        s.key("escape")
        assert len(tracks(s)) >= 3 and s.source() == source
        s.key("cmd+o")
        wait_for("browser active", lambda: s.focused("Open"))
        first = lambda: s.post("chooser")["chooser"]["first"]
        (track,) = tracks(s)
        drag(s, track, 0.0, 0.85)
        assert first() > 0
        drag(s, track, 0.85, 0.0)
        assert first() == 0
        s.key("escape")
        s.key("cmd+,")
        wait_for("settings active", lambda: s.focused("Settings"))
        (track,) = tracks(s)
        visible = lambda: [
            c["hint"]
            for c in s.post("controls")["controls"]
            if c["name"] == "settings.item"
        ]
        initial = visible()
        pulse(s, track, 7, target="settings")
        assert visible() != initial
        pulse(s, track, -7, target="settings")
        assert visible() == initial
        drag(s, track, 0.0, 0.99)
        assert visible() != initial
        drag(s, track, 0.99, 0.0)
        assert visible() == initial
        s.button("Dark theme")
        (track,) = tracks(s)
        drag(s, track, 0.01, 0.8)
        assert menu()["first"] > 0
        s.key("escape")
        s.key("cmd+w")
        assert s.source() == source
        print(
            "PASS theme menu, filtering and retirement, file chooser, Settings list and nested theme scrub"
        )
        s.trigger("preview.popout")
        wait_for(
            "preview detached",
            lambda: any("Preview" in w["title"] for w in s.post("windows")["windows"]),
        )
        view = lambda *args: s.post("preview-window", *args)
        track = next(
            t for t in view("controls")["controls"] if t["name"] == "scroll.track"
        )

        def held(kind, frac):
            view(
                "pointer", kind, track["x"], track["y"] + (frac - 0.5) * track["height"]
            )

        pulse(s, track, 4.125, target="preview")
        assert abs(view("geometry")["top"] - 99) < 0.1
        pulse(s, track, -4.125, target="preview")
        assert view("geometry")["top"] < 1
        held("down", 0.01)
        held("move", 0.7)
        wait_for("detached scrolled", lambda: view("geometry")["top"] > 40)
        held("up", 0)
        wait_for("detached returned", lambda: view("geometry")["top"] < 1)
        print("PASS detached preview drag and reversal")


def git_track(opts):
    with tempfile.TemporaryDirectory(prefix="ttt git scroll ") as folder:
        root = Path(folder).resolve()
        (root / "prefs").mkdir()
        repo = root / "work"
        repo.mkdir()
        subprocess.run(
            ["git", "init", "-q", "-b", "main"],
            cwd=repo,
            check=True,
            env=dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1"),
        )
        file = repo / "Story.typ"
        file.write_text("= Chapter\n")
        for n in range(80):
            (repo / f"unit-{n:03}.typ").write_text("Working tree\n")
        with opened(file, opts, root) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            wait_for(
                "Git tracks",
                lambda: len(s.post("wait", "git", 12000)["git"]["working"]) > 50,
            )
            maximize(s, "Git")
            track = min(tracks(s), key=lambda c: c["x"])
            rows = lambda: [
                c["hint"]
                for c in s.post("controls")["controls"]
                if c["name"] == "explore"
            ]
            base = rows()
            drag(s, track, 0.0, 0.75)
            assert rows() != base and any("unit-" in r for r in rows()), rows()[:5]
            if opts.capture:
                s.snapshot("Git - scrolled")
            drag(s, track, 0.75, 0.0)
            assert rows() == base
            print("PASS Git scroller in a private repository with 81 files")


def visibility(opts):
    from toolbar import change
    from window_alignment import pixels

    with workspace("Grips.typ", "One line.\n" * 500, opts, profile={"ltex": {"enabled": False}}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        source = s.controls()["source"]
        bar = min(tracks(s), key=lambda c: abs(c["x"] - source["x"] - source["width"] / 2))

        def strip(label):
            shot = s.post("snapshot")
            rgba, w, _, k = pixels(opts.binary, shot)
            k = int(k)
            if opts.capture:
                print("Capture", label, shot["path"], flush=True)
            right = round((bar["x"] + bar["width"] / 2) * k)
            top = round((bar["y"] - bar["height"] / 2 + 3) * k)
            return b"".join(rgba[4*(w*y + right - 7*k):4*(w*y + right - 1*k)]
                            for y in range(top, top + 12*k))

        idle = strip("Idle scroll track")
        s.post("window", "move", "editor", bar["x"], bar["y"])
        over = strip("Visible scroll grip")
        assert over != idle
        s.post("window", "move", "editor", source["x"], source["y"])
        time.sleep(1.2)
        assert strip("Restored idle scroll track") == idle
        change(s, "Auto-hide scrollbars", "auto_hide_scrollbars", False)
        time.sleep(1.2)
        assert strip("Persistent scroll grip") == over
        change(s, "Auto-hide scrollbars", "auto_hide_scrollbars", True)
        time.sleep(1.2)
        assert strip("Restored auto-hide") == idle
    print("PASS actual grip pixels at rest, hover, fade, always visible and restore", flush=True)


def run(opts):
    visibility(opts)
    menu_and_browser(opts)
    git_track(opts)
    source = "".join(f"Line {i}: a long document for scrolling.\n" for i in range(500))
    files = {f"chapter-{i:03}.txt": f"Chapter {i}\n" for i in range(100)}
    with workspace("main.typ", source, opts, files, {"ltex": {"enabled": False}}) as s:
        wait_for("editor and explorer scroll tracks", lambda: len(tracks(s)) >= 2)
        rail, editor = sorted(tracks(s), key=lambda t: t["x"])[:2]
        assert rail["x"] < editor["x"]
        drag(s, editor, 0.01, 0.72)
        wait_for("editor scrolled", lambda: s.post("editor")["scroll"] > 0)
        drag(s, editor, 0.72, 0.01)
        wait_for("editor returned to start", lambda: s.post("editor")["scroll"] < 1)
        before = [
            c["hint"] for c in s.post("controls")["controls"] if c["name"] == "explore"
        ]
        drag(s, rail, 0.01, 0.80)
        wait_for(
            "explorer scrolled",
            lambda: (
                before
                != [
                    c["hint"]
                    for c in s.post("controls")["controls"]
                    if c["name"] == "explore"
                ]
            ),
        )
        drag(s, rail, 0.80, 0.01)
        wait_for(
            "explorer returned to start",
            lambda: (
                before
                == [
                    c["hint"]
                    for c in s.post("controls")["controls"]
                    if c["name"] == "explore"
                ]
            ),
        )
        if opts.capture:
            s.snapshot("Scroll tracks")
    print("PASS editor and explorer scrollbar drag and reversal")

    warnings = "".join(
        f'#text(font: "Missing Face {i}")[Example]\n' for i in range(100)
    )
    with workspace(
        "warnings.typ",
        warnings,
        opts,
        profile={"ltex": {"enabled": False}, "auto_save": False},
    ) as s:
        s.trigger("view.problems")
        s.trigger("build.compile")
        wait_for(
            "compiler warnings", lambda: len(s.post("problems")["issues"]) >= 40, 30
        )
        body = s.controls()["panel.body"]

        def panel_track():
            return next(
                (
                    t
                    for t in tracks(s)
                    if abs(t["x"] - body["x"]) < body["width"] / 2
                    and abs(t["y"] - body["y"]) < body["height"] / 2
                ),
                None,
            )

        track = panel_track()
        assert track, "Problems scrollbar missing"
        drag(s, track, 0.01, 0.75)
        wait_for("Problems scrolled", lambda: s.post("panel")["first"] > 1)
        drag(s, panel_track(), 0.75, 0.01)
        wait_for("Problems returned to start", lambda: s.post("panel")["first"] == 0)
    print("PASS Problems scrollbar drag and reversal")


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
