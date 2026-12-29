"""Reach Problems, Activity and a real BTerm shell using only private Blood UI events."""
import argparse
from document import configure, workspace, wait_for

SOURCE = "= Panel focus\n\nStay here.\n"
PROFILE = {"ltex": {"enabled": False}, "preview_follow_edits": False}


def panel(s):
    return s.post("panel")


def choose(s, key, value):
    s.button("filter." + key)
    s.button("context." + value)


def height(s):
    return s.controls()["panel.body"]["height"] + s.controls()["panel.header"]["height"]


def partial(s, controls, pitch, inset=0):
    body = s.controls()["panel.body"]
    edge = body["y"] + body["height"]/2
    rows = [h for h in s.post("controls")["controls"] if h["name"].split(".", 1)[0] in controls]
    assert rows
    bottom = max(rows, key=lambda h: h["y"])
    assert bottom["y"] + bottom["height"]/2 == edge
    assert bottom["height"] == (body["height"]-inset) % pitch > 0, bottom
    assert panel(s)["visible"] == (body["height"]-inset)//pitch


def assert_search(s, text):
    s.key("cmd+f")
    s.key("cmd+a")
    s.key("backspace")
    assert not panel(s)["query"] and s.post("state")["pane"] == "panel.search"
    s.post("text", text)
    assert panel(s)["query"] == text
    assert "find.query" not in s.controls()


def scroll(s):
    assert not panel(s)["filters"]
    s.post("wheel", 0, -90)
    assert panel(s)["filters"]
    s.post("wheel", 0, 120)
    for _ in range(8):
        p = panel(s)
        assert not p["filters"] and p["first"] > 1
    s.post("wheel", 0, -10000)
    p = panel(s)
    assert p["filters"] and p["first"] == 0


def focus(opts):
    with workspace("panel-focus.typ", SOURCE, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(4)
        s.post("text", "x")
        original, position = s.source(), s.selection()
        assert original != SOURCE
        for name in ("Problems", "Activity"):
            s.post("focus", "preview")
            s.trigger("view." + name.lower())
            assert s.post("state")["pane"] == name
            h = height(s)
            for _ in range(2):
                s.button("panel." + name.lower())
                s.button("panel.header")
                assert s.post("state")["pane"] == name
                assert height(s) == h
            if name == "Problems":
                body = s.controls()["panel.body"]
                s.post("click", body["x"], body["y"] + body["height"] / 2 - 3)
            s.post("text", "wrong target")
            s.post("paste", "invalid")
            for key in ["cmd+a", "cmd+slash", "cmd+z", "enter", "backspace", "delete", "i", "cmd+alt+f"]:
                s.key(key)
            assert s.post("state")["pane"] == "panel.search"
            assert_search(s, name + " 🍎")
            s.key("cmd+a")
            s.post("paste", "Search")
            assert panel(s)["query"] == "Search"
            s.key("cmd+a")
            s.key("backspace")
            assert not panel(s)["query"]
            s.key("escape")
            assert s.post("state")["pane"] == name
            s.key("cmd+5")
            assert s.post("state")["pane"] == "source"
            assert s.source() == original and s.selection() == position
            s.post("text", "OK")
            assert s.source() == original[:position[0]] + "OK" + original[position[0]:]
            s.key("cmd+z")
            assert s.source() == original
        s.post("focus", "preview")
        s.key("ctrl+backtick")
        s.post("await", "ttt> ", 5000)
        s.post("text", "printf 'hand%s\\n' off")
        s.key("enter")
        s.post("await", "handoff", 5000)
        s.button("panel.problems")
        assert s.post("state")["pane"] == "Problems"
        s.key("cmd+5")
        assert s.source() == original and s.path.read_text() == SOURCE
        s.restore()
    print("PASS preview, Problems and Activity focus, search, protected editor and real shell handoff", flush=True)

def problems(opts):
    pair = "This sentence contains a misspelld word.\nThis is the the simple result.\n"
    text = pair * 24 + "#problems_fixture_unknown_command\n"
    with workspace("panel-problems.typ", text, opts, profile={**PROFILE, "english_grammar": True}) as s:
        s.key("cmd+5")
        s.button("panel.problems")
        s.post("wait", "writing", 30000)
        s.trigger("build.compile")
        wait_for("Compiler error", lambda: bool(s.post("problems")["compiler"]), 30)
        before = panel(s)
        assert not before["grouped"] and before["found"] >= 49, before["sources"]
        assert sum(e["source"] == "Harper" for e in before["rows"]) == 48
        partial(s, {"event", "problem"}, 18)
        if opts.capture:
            s.snapshot("Problems compact")
        scroll(s)
        choose(s, "source", "Harper")
        assert panel(s)["found"] == 48
        s.post("wheel", 0, 120)
        for _ in range(6):
            p = panel(s)
            assert p["filters"] and p["first"] > 1
        s.button("panel.search")
        s.button("panel.search")
        assert s.post("state")["pane"] == "panel.search" and panel(s)["first"] == p["first"]
        choose(s, "type", "Help")
        assert panel(s)["found"] == 48
        assert_search(s, "MISSPELLD")
        p = panel(s)
        assert p["found"] == 24 and p["source"] == "Harper" and p["state"] == "Help"
        assert all("misspelld" in p["rows"][line["index"]]["row"]["label"] for line in p["lines"])
        choose(s, "category", "Spelling")
        s.button("filter.group")
        p = panel(s)
        assert p["lines"][0]["count"] == 24 and p["lines"][0]["heading"] == "Harper · Help"
        if opts.capture:
            s.snapshot("Problems filtered")
        s.button("filter.fold")
        assert panel(s)["found"] == 24 and len(panel(s)["lines"]) == 1
        s.button("filter.fold")
        assert len(panel(s)["lines"]) == 25
        s.button("filter.group")
        assert_search(s, "nonsense to exclude all")
        assert panel(s)["found"] == 0 and not panel(s)["lines"]
        s.button("filter.clear")
        assert panel(s)["found"] == panel(s)["total"]
        choose(s, "type", "Error")
        p = panel(s)
        assert p["lines"] and all(p["rows"][line["index"]]["source"] != "Harper" for line in p["lines"])
        s.button("filter.clear")
        assert_search(s, "MISSPELLD")
        p = panel(s)
        # The second spelling result is not publication row 1. Check the
        # actual issue ID, location and focus after the filtered jump.
        i = p["lines"][1]["index"]
        assert i != 1 and p["rows"][i]["row"]["value"].startswith("issue:")
        s.button(f"problem.{i}")
        assert s.selection() == [len(pair) + pair.index("misspelld"), len("misspelld")], s.selection()
        assert s.source() == text == s.path.read_text() and s.post("state")["pane"] == "source"
    print("PASS 48 Harper results, compiler errors, scrolling, filters, groups, reset and original issue identity", flush=True)


def sample_memory(s):
    from runtime import process_footprints
    current = s.post("memory")
    assert panel(s)["memory"] is None
    assert not current["partial"] and current["at"]
    groups = current["groups"]
    sizes = [g["bytes"] for g in groups]
    assert sizes == sorted(sizes, reverse=True)
    assert current["total_bytes"] == sum(sizes) > 0
    assert current["processes"] == sum(g["processes"] for g in groups)
    assert all(set(g) == {"name", "processes", "bytes"} for g in groups)
    editor, = [g for g in groups if g["name"] == "Editor"]
    assert editor["processes"] == 1
    own = next(process_footprints(s.app.pid))[1]
    assert abs(editor["bytes"] - own) < max(10 * 2**20, own / 4)
    assert {g["name"] for g in groups}.isdisjoint({"Harper", "LTeX+"})


def activity(opts):
    with workspace("panel-activity.typ", SOURCE, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(3, 4)
        state = s.post("state")
        assert s.post("terminal")["terminal"]["count"] == 0
        s.trigger("view.activity")
        h = height(s)
        assert s.post("state")["pane"] == "Activity"
        wait_for("Git settles", lambda: all(r["state"] != "Working" for r in panel(s)["rows"] if r["source"] == "Git"))
        p = panel(s)
        assert p["grouped"] and len(p["sources"]) == 6 and p["found"] == p["total"] == len(p["rows"])
        records = {r["row"]["label"]: r for r in p["rows"]}
        for name in ["Overleaf", "LaTeXdiff", "TeXdoc", "Citation import", "Table values", "Biber runtime cache",
                     "Component downloads", "Terminal", "Harper", "LTeX+"]:
            assert records[name]["state"] == "Inactive", records[name]
        assert records["Local versions"]["state"] == "Idle"
        assert s.post("terminal")["terminal"]["count"] == 0
        assert records["Vector view" if opts.interactive else "PDFium preview"]["state"] != "Inactive"
        service = s.controls()["service.Typst"]
        hint = s.post("hover", service["x"], service["y"])["hint"]
        assert "Typst" in hint and "Compiles" in hint
        s.post("hover", 0, 0)
        if opts.capture:
            s.snapshot("Activity")
        sample_memory(s)
        target = s.controls()["activity.memory"]
        s.post("window", "click", "editor", target["x"], target["y"])
        wait_for("Memory through the window inbox", lambda: panel(s)["memory"] is not None)
        sample = panel(s)["memory"]
        assert sample["total_bytes"] and height(s) == h
        assert s.post("terminal")["terminal"]["count"] == 0
        s.post("memory")
        assert sample == panel(s)["memory"]
        if opts.capture:
            s.snapshot("Memory")
        close = s.controls()["memory.close"]
        s.post("window", "click", "editor", close["x"], close["y"])
        wait_for("Memory dismissed", lambda: panel(s)["memory"] is None)
        assert "memory.summary" not in s.controls() and panel(s)["memory"] is None
        # Make the user's preferred size short enough to force overflow
        # even with all six compact rows visible in a wide window.
        split = s.controls()["split.panel"]
        s.post("drag", split["x"], split["y"], split["x"], split["y"] + 101)
        assert height(s) == h - 101
        partial(s, {"filter", "service"}, 19, 2)
        h = height(s)
        scroll(s)
        choose(s, "source", "Git")
        assert panel(s)["found"] == len([r for r in p["rows"] if r["source"] == "Git"])
        selected = records["Git status"]["state"]
        choose(s, "type", selected)
        assert_search(s, "StAtUs")
        p = panel(s)
        assert p["found"] == 1 and p["rows"][p["lines"][1]["index"]]["row"]["label"] == "Git status"
        s.button("filter.fold")
        assert len(panel(s)["lines"]) == 1 and panel(s)["lines"][0]["closed"]
        s.button("filter.fold")
        s.button("filter.group")
        assert not panel(s)["grouped"] and len(panel(s)["lines"]) == 1
        s.button("panel.problems")
        assert panel(s)["source"] == "" and s.post("state")["pane"] == "Problems"
        assert_search(s, "another filter")
        s.button("panel.activity")
        p = panel(s)
        assert p["query"] == "StAtUs" and p["source"] == "Git" and p["state"] == selected and p["found"] == 1
        assert_search(s, "nothing to see")
        assert panel(s)["found"] == 0 and not panel(s)["lines"]
        s.button("filter.clear")
        s.button("filter.group")
        assert panel(s)["found"] == panel(s)["total"] and panel(s)["grouped"]
        s.button("panel.problems")
        assert panel(s)["query"] == "another filter"
        assert height(s) == h
        s.button("panel.activity")
        assert height(s) == h
        assert s.source() == SOURCE and s.selection() == state["selection"]
        assert s.post("state")["chrome"]["tabs"] == state["chrome"]["tabs"]
        s.button("filter.clear")
        s.post("resize", 640, 480)
        assert_search(s, "Terminal")
        assert panel(s)["found"] == 1
        if opts.capture:
            s.snapshot("Activity narrow")
        s.button("activity.memory")
        assert panel(s)["query"] == "Terminal"
        summary = s.controls()["memory.summary"]
        tip = s.post("hover", summary["x"], summary["y"])["hint"]
        assert "All windows" in tip and "Editor" in tip and "MiB" in tip
        if opts.capture:
            s.snapshot("Narrow memory breakdown")
        s.post("hover", 0, 0)
        s.button("memory.refresh")
        s.button("panel.problems")
        assert "activity.memory" not in s.controls()
        s.button("panel.activity")
        assert panel(s)["memory"] is None and panel(s)["query"] == "Terminal"
        assert s.source() == SOURCE and s.selection() == state["selection"]
    print("PASS one-shot Activity memory count, filter retention and narrow breakdown", flush=True)
    print("PASS read-only Activity inventory, exact service filtering, grouping, handoff and preserved panel height", flush=True)


def preview_status(opts):
    name, body = ("Live.typ", "= Live\n") if opts.interactive else ("Notes.md", "# Notes\n")
    with workspace(name, body, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.trigger("view.activity")

        def service(name):
            return next(row for row in panel(s)["rows"] if row["row"]["label"] == name)

        viewer = "Live preview" if opts.interactive else "PDFium preview"
        wait_for("idle page renderer", lambda: service(viewer)["state"] == "Idle")
        if not opts.interactive:
            assert service("Typst")["state"] == "Idle" and "Markdown" in service("Typst")["row"]["detail"]
        assert service("Export PDF")["row"]["detail"] == "Preview only"
        s.button("build.toggle_automatic_compilation")
        wait_for("paused renderer", lambda: service(viewer)["state"] == "Inactive")
        assert "paused" in service(viewer)["row"]["detail"]
        if opts.interactive:
            assert service("Tinymist")["state"] != "Inactive"
        s.button("build.compile")
        assert s.post("wait", "export", 30000)["exported"]
        wait_for("Activity save receipt", lambda: service("Export PDF")["row"]["detail"] == "PDF saved")
        assert service(viewer)["state"] == "Inactive" and s.path.with_suffix(".pdf").is_file()
        if opts.capture:
            s.snapshot("Paused " + viewer)
        s.button("build.toggle_automatic_compilation")
        wait_for("resumed renderer", lambda: service(viewer)["state"] == "Idle")
        assert s.path.read_text() == body
    print("PASS", viewer, "pause, independent export and resume in Activity", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    focus(options)
    problems(options)
    activity(options)
    preview_status(options)
