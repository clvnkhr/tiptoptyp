"""Drive page and source context menus without passing pointer events to the OS."""
import argparse
import json
import time

from document import configure, workspace, wait_for, EVIDENCE
from resize import settled
from synctex import SOURCE, CHAPTER, SECOND

TYP = "= First\n\n#pagebreak()\n\nSecond page information.\n\n#pagebreak()\n\nLast page."
BASE = {"enabled": True, "duration_ms": 900, "size_percent": 100, "style": "Rings"}
PROFILE = {"ltex": {"enabled": False}, "preview_follow_edits": False}


def changed(s, key, value):
    s.key("cmd+,")
    s.post("text", key)
    s.key("enter")
    if type(value) is not bool:
        if isinstance(value, int):
            s.key("cmd+a")
        s.post("text", str(value))
        s.key("enter")
    profile = s.path.parent / "prefs/app.ron"

    def saved():
        node = json.loads(json.loads(profile.read_text())["tiptoptyp.settings.v1"])
        for part in key.split("."):
            node = node.get(part, {})
        return node == value
    wait_for(f"saved {key} = {value}", saved)
    s.key("cmd+w")


def child(s, detached, *args):
    return s.post("preview-window", *args) if detached else s.post(*args)


def position(s, pos):
    s.select(pos)
    cur = s.post("ime")
    assert cur["enabled"]
    return cur["x"], cur["y"] + 6


def page_position(s, detached, g, px, py):
    b = next(r for r in child(s, detached, "controls")["controls"] if r["name"] == "preview")
    f = next(v for v in g["pages"] if v["page"] == 2)
    return (b["x"] - b["width"]/2 + f["x"] + px*g["scale"],
            b["y"] - b["height"]/2 + f["y"] + py*g["scale"])


def visible(s, which, target, settings):
    def observation():
        return s.post("cues")[which]
    if not settings["enabled"]:
        time.sleep(.14)
        assert not observation()["live"] and not observation()["waiting"] and observation()["frames"] == 0
        return
    wait_for(f"live {which} cue", lambda: observation()["live"] and observation()["frames"] >= 2, 4)
    cue = observation()
    assert cue["options"] == settings and cue["radius"] > 5, cue
    assert abs(cue["x"] - target[0]) < 1.1 and abs(cue["y"] - target[1]) < 1.1, (cue, target)


def expired(s):
    def idle():
        view = s.post("cues")
        return not view["scheduled"] and all(not view[k]["live"] and not view[k]["waiting"] for k in ("source", "preview"))
    wait_for("cue retirement", idle, 4)
    before = s.post("cues")
    time.sleep(.12)
    assert idle() and s.post("cues") == before


def menu(s, opts, detached, preview=BASE, source=BASE, capture=False):
    pos = TYP.index("Second page") if opts.interactive else SECOND
    original = s.source()
    geometry = settled(s, detached=detached)
    if geometry["page"] == 2:
        s.trigger("preview.previous_page")
    settled(s, 1, detached)
    x, y = position(s, pos + 2)
    s.select(0, len(original))
    selection = s.selection()
    s.post("context", x, y)
    assert s.menu_open("Editor actions") and s.post("menu")["menu"]["bounds"][1] >= 32
    hit = s.controls()["context.edit.sync_preview"]
    s.post("hover", hit["x"], hit["y"])
    assert s.selection() == selection and child(s, detached, "geometry")["page"] == 1
    s.post("click", hit["x"], hit["y"])
    g = settled(s, 2, detached)
    assert s.selection() == selection and not g["automatic"] and g["marker"]["page_no"] == 2
    target = page_position(s, detached, g, g["marker"]["x"], g["marker"]["y"])
    visible(s, "preview", target, preview)
    if capture:
        print("Capture preview cue", child(s, detached, "snapshot")["path"], flush=True)
    s.select(0)
    xy = (75, 78) if opts.interactive else (163, 133)
    x, y = page_position(s, detached, g, *xy)
    child(s, detached, "context", x, y)
    selected = child(s, detached, "menu")["menu"]
    assert selected["title"] == "Preview actions" and selected["bounds"][1] >= 32
    hit = next(c for c in child(s, detached, "controls")["controls"] if c["name"] == "context.preview.reveal_source")
    child(s, detached, "pointer", "move", hit["x"], hit["y"])
    assert s.selection() == [0, 0] and child(s, detached, "geometry")["page"] == 2
    if capture:
        print("Capture preview menu", child(s, detached, "snapshot")["path"], flush=True)
    child(s, detached, "click", hit["x"], hit["y"])
    wait_for("inverse mapping", lambda: pos <= s.selection()[0] <= pos+2)
    assert s.post("state")["pane"] == "source"
    ime = s.post("ime")
    assert ime["enabled"]
    visible(s, "source", (ime["x"], ime["y"]+ime["height"]/2), source)
    observed = time.monotonic()
    if capture:
        s.snapshot("source cue")
    if source["enabled"] and source["duration_ms"] > 1000:
        # PNG encoding takes time too. Sample the 1500 ms cue just over
        # a second after observing it, including time spent in snapshot.
        time.sleep(max(0, observed + 1.02 - time.monotonic()))
        assert s.post("cues")["source"]["live"]
    expired(s)
    assert original == s.source() == s.path.read_text()


def gestures(s, opts):
    pos = TYP.index("Second page") if opts.interactive else SECOND
    xy = (75, 78) if opts.interactive else (163, 133)
    g = settled(s, 2)
    x, y = page_position(s, False, g, *xy)
    for gesture in ("Disabled", "ModifierClick", "DoubleClick", "Click"):
        changed(s, "preview_source_trigger", gesture)
        s.select(0)
        s.post("click", x, y)
        if gesture != "Click":
            time.sleep(.07)
            assert s.selection() == [0, 0], gesture
            if gesture == "Disabled":
                s.post("click", x, y, "cmd")
                time.sleep(.18)
                assert s.selection() == [0, 0]
                continue
            s.post("click", x, y, *(("cmd",) if gesture == "ModifierClick" else ()))
        wait_for(f"reverse {gesture}", lambda: pos <= s.selection()[0] <= pos+2)
    for gesture in ("Disabled", "ModifierClick", "Click", "DoubleClick"):
        changed(s, "source_preview_trigger", gesture)
        if settled(s)["page"] == 2:
            s.trigger("preview.previous_page")
        settled(s, 1)
        x, y = position(s, pos + 2)
        s.select(0)
        s.post("click", x, y)
        if gesture != "Click":
            time.sleep(.07)
            assert s.post("geometry")["page"] == 1, gesture
            if gesture == "Disabled":
                s.post("click", x, y, "cmd")
                time.sleep(.18)
                assert s.post("geometry")["page"] == 1
                continue
            s.post("click", x, y, *(("cmd",) if gesture == "ModifierClick" else ()))
        settled(s, 2)
    assert s.source() == s.path.read_text()
    print("PASS single, double, Command-click and disabled gestures in both directions", flush=True)


def check(opts, full=False):
    name = "jump-full.typ" if full else "jump-partial.typ" if opts.interactive else "jump.tex"
    original = TYP if opts.interactive else SOURCE
    with workspace(name, original, opts, files={"part.tex": CHAPTER}, profile=PROFILE,
                   extra=("--interactive",) if full else ()) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        menu(s, opts, False, capture=opts.capture)
        print("PASS source location inside selection, menu travel, forward and reverse mapping, focus and timer retirement", flush=True)
        custom = dict(BASE, duration_ms=1500, size_percent=150, style="Pulse")
        for which in ("preview", "source"):
            for field in ("duration_ms", "size_percent", "style"):
                changed(s, f"{which}_reveal_animation.{field}", custom[field])
        s.trigger("preview.popout")
        settled(s, 2, detached=True)
        menu(s, opts, True, custom, custom, opts.capture)
        child(s, True, "close")
        print("PASS detached menu with independent responder and 1500 ms 150% pulse", flush=True)
        changed(s, "preview_reveal_animation.enabled", False)
        menu(s, opts, False, dict(custom, enabled=False), custom)
        changed(s, "preview_reveal_animation.enabled", True)
        changed(s, "source_reveal_animation.enabled", False)
        changed(s, "preview_reveal_animation.style", "Spotlight")
        menu(s, opts, False, dict(custom, style="Spotlight"), dict(custom, enabled=False))
        changed(s, "source_reveal_animation.enabled", True)
        for which in ("preview", "source"):
            for field in ("duration_ms", "size_percent", "style"):
                changed(s, f"{which}_reveal_animation.{field}", BASE[field])
        print("PASS independent Off switches keep both destinations, Spotlight and preferences restored", flush=True)
        gestures(s, opts)
    trace = (EVIDENCE / f"journey-{name}.log").read_text()
    assert "ui.preview.bounds" in trace and original not in trace


def centered(opts):
    from synctex import click
    source = ("\\documentclass[letterpaper]{article}\n\\begin{document}\n"
              + "% space\n" * 90 + "Target word\n" + "% space\n" * 86 + "\\end{document}\n")
    profile = {**PROFILE, "source_reveal_animation": dict(BASE, enabled=False)}
    with workspace("Center.tex", source, opts, profile=profile) as s:
        s.renderer("PDFium")
        s.post("resize", 1100, 670)

        def ratio():
            ime = s.post("ime")
            box = s.controls()["source"]
            return 0.5 + (ime["y"] + ime["height"] / 2 - box["y"]) / box["height"]

        click(s)
        wait_for("centered inverse jump", lambda: s.selection()[0] > 0 and 1/3 <= ratio() <= 2/3)
        if opts.capture:
            s.snapshot("Centered SyncTeX jump")
        for line in (151, 20, 121):
            s.trigger("editor.goto_line")
            s.post("text", str(line))
            s.key("enter")
            offset = sum(map(len, source.splitlines(True)[:line - 1]))
            wait_for("line destination", lambda: s.selection()[0] == offset)
            assert 1/3 <= ratio() <= 2/3, (line, ratio())
    print("PASS middle-third Go to Line and SyncTeX with effects off", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    if not options.interactive:
        centered(options)
    check(options)
    if options.interactive:
        check(options, True)
