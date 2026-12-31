"""Cursor-free inspector of the active renderer, pinch anchor and macOS window cycle."""
import argparse

from document import configure, wait_for, workspace
from resize import settled


def windows(s):
    return s.post("windows")["windows"]


def active(s):
    return [w["title"] for w in windows(s) if w["focused"]]


def magnify(s, detached):
    root = ("preview-window",) if detached else ()
    b = next(h for h in s.post(*root, "controls")["controls"] if h["name"] == "preview")
    before = settled(s, detached=detached)
    x, y = b["x"] + 13, b["y"] - 27
    target = "preview" if detached else "editor"
    s.post("window", "pinch", target, x, y, 1.45)
    wait_for("host magnification", lambda: s.post(*root, "geometry")["scale"] > before["scale"] * 1.4)
    after = settled(s, detached=detached)
    assert abs(after["scale"] / before["scale"] - 1.45) < .001, (before, after)
    for key, size, point in (("x", "width", x), ("y", "height", y)):
        local = point - b[key] + b[size] / 2
        def source(g):
            return (local - g["pages"][0][key]) / g["scale"]
        assert abs(source(after) - source(before)) < 1.2, (key, before, after)
    s.post(*root, "pinch", 1/1.45, x, y)
    back = settled(s, detached=detached)
    assert abs(back["scale"] - before["scale"]) < .001
    print("PASS", target, "pinch, fixed point and inverse gesture")


def main():
    opts = configure(argparse.ArgumentParser())
    text = "= Start\n" + "Here are some words.\n" * 130
    with workspace("Pinch.typ", text, opts, {}, {"ltex": {"enabled": False}}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        first = active(s)
        assert len(first) == 1
        magnify(s, False)
        scale = settled(s)["scale"]
        b = next(h for h in s.post("controls")["controls"] if h["name"] == "source")
        s.post("window", "pinch", "editor", b["x"], b["y"], 1.9)
        assert settled(s)["scale"] == scale
        s.trigger("preview.popout")
        magnify(s, True)
        s.post("window", "key", "preview", "cmd+`")
        wait_for("document focused from detached preview", lambda: active(s) == first)
        s.post("window", "key", "editor", "cmd+shift+`")
        wait_for("preview was next", lambda: active(s) != first)
        s.post("preview-window", "close")
        s.key("cmd+,")
        wait_for("settings", lambda: s.focused("Settings"))
        s.post("window", "key", "settings", "cmd+`")
        wait_for("document focused from settings", lambda: active(s) == first)
        s.post("window", "key", "editor", "cmd+shift+`")
        wait_for("settings focused in reverse", lambda: s.focused("Settings"))
        s.key("cmd+w")
        s.trigger("file.new_window")
        wait_for("second window", lambda: len(windows(s)) == 2 and active(s) != first)
        second = active(s)
        for key, name in (("cmd+`", first), ("cmd+shift+`", second), ("cmd+`", first)):
            s.post("window", "key", "editor", key)
            wait_for("cycle " + key, lambda: active(s) == name)
        assert s.source() == text
        print("PASS reversible document, settings and preview cycling without text insertion")


if __name__ == "__main__":
    main()
