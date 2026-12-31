"""Exercise scrollbar press, drag, release and reversal in the rendered app."""
import argparse

from document import configure, workspace, wait_for


def tracks(s):
    return [c for c in s.post("controls")["controls"] if c["name"] == "scroll.track"]


def drag(s, track, start, end):
    top = track["y"] - track["height"] / 2
    s.post("drag", track["x"], top + track["height"] * start,
           track["x"], top + track["height"] * end)


def run(opts):
    source = "".join(f"Line {i}: a long document for scrolling.\n" for i in range(500))
    files = {f"chapter-{i:03}.txt": f"Chapter {i}\n" for i in range(100)}
    with workspace("main.typ", source, opts, files, {"ltex": {"enabled": False}}) as s:
        wait_for("editor and explorer scroll tracks", lambda: len(tracks(s)) >= 2)
        rail, editor = sorted(tracks(s), key=lambda t: t["x"])[:2]
        assert rail["x"] < editor["x"]
        drag(s, editor, .01, .72)
        wait_for("editor scrolled", lambda: s.post("editor")["scroll"] > 0)
        drag(s, editor, .72, .01)
        wait_for("editor returned to start", lambda: s.post("editor")["scroll"] < 1)
        before = [c["hint"] for c in s.post("controls")["controls"] if c["name"] == "explore"]
        drag(s, rail, .01, .80)
        wait_for("explorer scrolled", lambda: before != [
            c["hint"] for c in s.post("controls")["controls"] if c["name"] == "explore"])
        drag(s, rail, .80, .01)
        wait_for("explorer returned to start", lambda: before == [
            c["hint"] for c in s.post("controls")["controls"] if c["name"] == "explore"])
        if opts.capture:
            s.snapshot("Scroll tracks")
    print("PASS editor and explorer scrollbar drag and reversal")

    warnings = "".join(f'#text(font: "Missing Face {i}")[Example]\n' for i in range(100))
    with workspace("warnings.typ", warnings, opts, profile={"ltex": {"enabled": False}, "auto_save": False}) as s:
        s.trigger("view.problems")
        s.trigger("build.compile")
        wait_for("compiler warnings", lambda: len(s.post("problems")["issues"]) >= 40, 30)
        body = s.controls()["panel.body"]
        def panel_track():
            return next((t for t in tracks(s) if abs(t["x"] - body["x"]) < body["width"] / 2
                         and abs(t["y"] - body["y"]) < body["height"] / 2), None)
        track = panel_track()
        assert track, "Problems scrollbar missing"
        drag(s, track, .01, .75)
        wait_for("Problems scrolled", lambda: s.post("panel")["first"] > 1)
        drag(s, panel_track(), .75, .01)
        wait_for("Problems returned to start", lambda: s.post("panel")["first"] == 0)
    print("PASS Problems scrollbar drag and reversal")


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
