"""The status_notifications fixture, driven with private input and pasteboard."""
import argparse
import json
from pathlib import Path
import sys
import tempfile
import time

from document import ROOT, configure, opened, wait_for, workspace, status_anchor
from window_alignment import pixels
from preview_jump import changed

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_git_journeys import prepare_status_notifications_fixture, git_fixture_command

ERROR = "Git · Add a remote URL in Configure Git before you push."


def status(s):
    return s.post("status")["status"]


def filenames(opts):
    with workspace("Error model.txt", "Measurements\n", opts, profile={"auto_save": False, "ltex": {"enabled": False}}) as s:
        def success(message):
            chrome = s.post("state")["chrome"]
            assert chrome["caption"] == message and chrome["mark"] == "Done" and not chrome["failed"]
            assert not status(s)["error"]

        success("Opened Error model.txt")
        s.post("text", "Statistics. ")
        s.key("cmd+s")
        wait_for("successful save", lambda: s.post("state")["chrome"]["status"] == "Saved Error model.txt")
        success("Saved Error model.txt")
        assert s.path.read_text() == "Statistics. Measurements\n"
        if opts.capture:
            s.snapshot("Success with error in filename")
    print("PASS opening and saving a filename containing Error reports success", flush=True)


def notifications(opts):
    with tempfile.TemporaryDirectory(prefix="ttt notices ") as folder:
        root = Path(folder).resolve()
        path = prepare_status_notifications_fixture(root)
        (root/"prefs").mkdir()
        (root/"prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": "{}"}))
        with opened(path, opts, root) as s:
            s.post("wait", "git")
            s.button("git.push")
            assert s.post("state")["chrome"]["status"] == ERROR and status(s)["error"]
            assert s.post("state")["chrome"]["mark"] == "Problem"
            s.button("Git")
            assert "git.push" not in s.controls() and s.post("state")["chrome"]["status"] == ERROR
            s.key("cmd+1")
            assert s.post("state")["chrome"]["status"] == "Hid Explorer"
            report = status(s)
            assert report["enabled"] and report["timer"]
            x, y, w, h = report["lane"]
            previous = report["floating"][0]
            assert previous["text"] == ERROR
            a, b, width, height = previous["bounds"]
            assert a == x and width == w and 0 <= y - (b+height) <= 12
            if opts.capture:
                s.snapshot("floating error")
            s.key("cmd+alt+shift+h")
            assert s.menu_open("Recent status")
            head = status(s)
            assert head["index"] == 0 and head["selected"] == "Hid Explorer" and head["input"] == "⌘1"
            s.key("down")
            selected = status(s)
            assert selected["selected"] == ERROR and selected["error"] and selected["input"] == "Click"
            assert selected["index"] == 1 and len(selected["time"]) == 8
            s.key("enter")
            assert s.post("clipboard")["clipboard"] == ERROR
            if opts.capture:
                s.snapshot("selected error")
            s.key("home")
            assert status(s) == head
            s.key("cmd+c")
            assert s.post("clipboard")["clipboard"] == "Hid Explorer"
            s.key("end")
            assert status(s)["index"] == head["count"] - 1
            s.post("resize", 640, 400)
            assert not s.menu_open("Recent status")
            s.key("cmd+alt+shift+h")
            assert s.menu_open("Recent status") and not s.post("state")["modal"]
            s.button("status.item.1")
            s.button("status.copy")
            assert s.post("clipboard")["clipboard"] == ERROR
            if opts.capture:
                s.snapshot("compact recent status")
            s.key("escape")
            s.post("resize", 1512, 887)
            s.key("f6")
            assert s.post("state")["pane"] == "source"
            s.button("view.status_history")
            assert s.menu_open("Recent status") and status(s)["index"] == 0
            s.key("escape")
            s.key("cmd+1")
            s.post("wait", "git")
            floats = status(s)["floating"]
            assert floats
            a, b, _, height = floats[0]["bounds"]
            s.post("hover", a+5, b+height/2)
            assert not status(s)["timer"]
            s.button("status.dismiss")
            assert not status(s)["floating"] and status(s)["count"] > 2
            changed(s, "floating_status_history", False)
            assert not status(s)["enabled"] and not status(s)["floating"]
            s.button("Git")
            s.post("wait", "git")
            s.button("git.push")
            assert s.post("state")["chrome"]["status"] == ERROR and not status(s)["floating"]
            assert not git_fixture_command(root, "remote")
            assert s.source() == path.read_text()
        print("PASS Git failure, collapse, geometry, shortcut, full copy, compact inline history, dismiss and opt-out", flush=True)


def compact(opts):
    from preview_find import PAPER, PROFILE
    profile = {**PROFILE, "floating_status": {"hold_seconds": 60}, "interface_theme": "Dark"}
    with workspace("Small.typ", PAPER, opts, profile=profile) as s:
        renderer = "Tinymist" if opts.interactive else "PDFium"
        s.renderer(renderer)
        s.post("resize", 640, 400)
        s.key("cmd+alt+f")
        s.trigger("view.problems")
        s.post("focus", "preview")
        s.key("cmd+f")
        before = status(s)
        assert before["count"] >= 2 and before["timer"]
        status_anchor(before)
        if opts.capture:
            s.snapshot("Short editor")
        s.post("resize", 900, 570)
        drag = s.controls()["preview.drag"]
        s.post("pointer", "down", drag["x"], drag["y"])
        s.post("pointer", "move", drag["x"], 310)
        s.post("pointer", "up", drag["x"], 310)
        bar = s.controls()["preview.bar"]
        recent = status(s)["floating"]
        assert recent and status(s)["timer"]
        status_anchor(status(s))
        for row in recent:
            x, y, w, h = row["bounds"]
            assert y > bar["y"] + bar["height"]/2 or x+w < bar["x"] - bar["width"]/2
        s.post("hover", x+4, y+h/2)
        assert "status.dismiss" in s.controls() and not status(s)["timer"]
        s.post("resize", 640, 400)
        compacted = status(s)
        status_anchor(compacted)
        assert compacted["timer"] and "status.dismiss" not in s.controls()
        s.post("resize", 900, 570)
        assert status(s)["floating"] and status(s)["timer"] and "status.dismiss" not in s.controls()
        assert status(s)["count"] >= before["count"] and s.source() == PAPER
        if opts.capture:
            s.snapshot("Moved toolbar")
        print("PASS", renderer, "Find, Problems, moved preview, resize while hovering and retained history")


def scale(opts):
    from preview_find import PAPER, PROFILE
    for pct in [75, 150]:
        profile = {**PROFILE, "interface_theme": "Light", "ui_scale_percent": pct,
                   "floating_status": {"hold_seconds": 60}}
        with workspace("Small.typ", PAPER, opts, profile=profile) as s:
            renderer = "Tinymist" if opts.interactive else "PDFium"
            s.renderer(renderer)
            s.post("resize", 640, 400)
            s.key("cmd+alt+f")
            s.trigger("view.problems")
            s.post("focus", "preview")
            s.key("cmd+f")
            before = status(s)
            assert before["lane"][2] >= 125 * pct/100, before
            status_anchor(before, pct)
            if opts.capture:
                s.snapshot(f"{pct}% status")
            s.select(0, 13)
            after = status(s)
            assert after["lane"][2] >= 125 * pct/100 and after["lane"][2] <= before["lane"][2]
            s.select(0)
            assert status(s)["lane"] == before["lane"]
            print("PASS", renderer, pct, "percent footer fits position, selection and status")


def shadow(opts):
    # Compare the exact same viewport with and without the floating label.
    # Blank spaces within the text and the hover button must keep the tint.
    for mode in ("Light", "Dark"):
        prefs = {"interface_theme": mode, "status_input": False,
                 "window_background": {"enabled": True, "opacity_percent": 48, "blur": False},
                 "floating_status": {"max_lines": 1, "hold_seconds": 40, "max_opacity_percent": 93}}
        with workspace("Floating.typ", "= Title\n\nQuiet background\n", opts, profile=prefs) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.key("cmd+1")
            s.key("cmd+1")
            report = status(s)
            row = report["floating"][0]
            x, y, width, h = row["bounds"]
            window_width = s.post("state")["window"]["size"][0]
            assert row["text"] == "Hid Explorer" and width == min(report["lane"][2], window_width-x-6)
            assert x == report["lane"][0] < s.controls()["split.sidebar"]["x"]
            s.post("hover", x+4, y+h/2)
            before = s.post("snapshot")
            s.button("status.dismiss")
            assert not status(s)["floating"]
            after = s.post("snapshot")
            p, w, _, scale = pixels(opts.binary, before)
            q = pixels(opts.binary, after)[0]
            for start, end in ((-20, 0), (0, 66)):
                delta = [p[i] - q[i] for v in range(round(y*scale), round((y+h)*scale))
                         for u in range(round((x+start)*scale), round((x+end)*scale))
                         for i in [4*(u+v*w)+3]]
                assert delta.count(0) > len(delta)*.20, (mode, start, "background fill")
                assert sum(4 < d < 95 for d in delta) > len(delta)*.10, (mode, start, "shadow")
                assert max(delta) > 100, (mode, start, "ink")
            if opts.capture:
                print("Capture", mode, "floating text", before["path"], flush=True)
        print("PASS", mode, "floating glyphs, clear gaps, shadow and hover target", flush=True)


def stack(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    for pct, style in [(75, "Light"), (100, "Dark"), (150, "Dark")]:
        prefs = {"interface_theme": style, "ui_scale_percent": pct, "auto_save": False,
                 "ltex": {"enabled": False}, "floating_status": {"hold_seconds": 60}}
        with workspace("Stack.typ", "= Activity\n", opts, profile=prefs) as s:
            s.renderer(engine)
            s.post("resize", 1056, 680)
            for _ in range(4):
                s.key("cmd+1")
            report = status(s)
            rows = report["floating"]
            assert len(rows) >= 3
            top = min(row["bounds"][1] for row in rows)
            lane = report["lane"]
            assert all(r["bounds"][0] == lane[0] for r in rows)
            assert abs(lane[0] - 28*pct/100) < .1
            buttons = []
            for row in rows:
                x, y, w, h = row["bounds"]
                s.post("hover", x+5, y+h/2)
                dismiss = [c for c in s.post("controls")["controls"] if c["name"] == "status.dismiss"]
                assert len(dismiss) == 1 and abs(dismiss[0]["y"] - top - h/2) < .1, dismiss
                buttons.extend(dismiss)
                assert not status(s)["timer"]
            assert all(b == buttons[0] for b in buttons)
            close = buttons[0]
            for row in rows:
                s.post("hover", close["x"], row["bounds"][1])
                assert s.controls()["status.dismiss"] == close
            s.post("hover", close["x"], close["y"])
            if opts.capture:
                s.snapshot(f"Aligned stack {pct}%")
            s.post("click", close["x"], close["y"])
            after = status(s)
            assert not after["floating"] and not after["timer"] and "status.dismiss" not in s.controls()
            assert after["count"] == report["count"] and "split.sidebar" in s.controls()
            assert s.post("state")["chrome"]["status"] == "Showed Explorer"
            print("PASS", engine, pct, "percent, one stationary close target, all rows dismissed, current status retained")


def timing(opts):
    with tempfile.TemporaryDirectory(prefix="ttt timing ") as folder:
        root = Path(folder).resolve()
        source = root / "timer.txt"
        source.write_text("test")
        prefs = {"status_input": False,
                 "floating_status": {"max_lines": 1, "hold_seconds": 0, "fade_seconds": 1,
                                     "max_opacity_percent": 70, "rise_px": 16},
                 "shortcut_overrides": {"edit.copy": "Primary+Shift+Y", "dialog.accept": "Primary+Enter"}}
        (root/"prefs").mkdir()
        (root/"prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(prefs)}))
        with opened(source, opts, root) as s:
            s.key("cmd+1")
            s.key("cmd+1")
            snap = status(s)
            assert len(snap["floating"]) == 1
            before = snap["floating"][0]
            assert before["alpha"] <= .701
            time.sleep(.25)
            after = status(s)["floating"][0]
            assert after["alpha"] < before["alpha"] and after["bounds"][1] < before["bounds"][1]
            s.post("hover", after["bounds"][0]+5, after["bounds"][1]+8)
            time.sleep(1.05)
            assert status(s)["floating"] and not status(s)["timer"]
            s.post("hover", 550, 200)
            wait_for("fade", lambda: not status(s)["floating"], 3)
            assert not status(s)["timer"]
            s.key("cmd+alt+shift+h")
            assert not status(s)["input"]
            s.key("cmd+c")
            s.key("enter")
            assert not s.post("clipboard")["clipboard"]
            s.key("cmd+shift+y")
            assert s.post("clipboard")["clipboard"] == "Showed Explorer"
            s.key("down")
            s.key("cmd+enter")
            assert s.post("clipboard")["clipboard"] == "Hid Explorer"
            s.key("escape")
            assert s.source() == "test"
        print("PASS fade, rise, hover, no idle timer, input suppression and remapped accept/copy", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    filenames(options)
    stack(options)
    notifications(options)
    timing(options)
    shadow(options)
    compact(options)
    scale(options)
