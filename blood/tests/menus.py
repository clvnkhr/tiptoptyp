"""Exercise transient menus without taking focus from the user's desktop."""
import argparse

from document import configure, workspace, wait_for
from settings_search import prefs
from terminal import start, run
from window_alignment import PROFILE, SOURCE, frame_check


def menu(s, name):
    state = s.post("state")
    active = s.post("menu")["menu"]
    assert active and active["title"] == name and not state["modal"], (name, active)
    assert state["window"]["menu"] == name and state["window"]["responder"] == "menu"
    assert s.menu_open(name)
    x, y, w, h = active["bounds"]
    width, height = state["window"]["size"]
    assert x >= 5 and y >= 32 and x+w <= width-5 and y+h <= height-5, active
    return active


def closed(s):
    assert not s.post("state")["modal"] and s.post("menu")["menu"] is None
    assert not any(k.startswith("menu.item.") for k in s.controls())


def shot(s, frames, label, settings=False):
    controls = s.post("controls")["controls"]
    frames.append((dict(s.post("snapshot"), label=label), controls, "settings" if settings else ""))


def point(s, name, kind="click"):
    c = s.controls()[name]
    if kind == "click":
        s.post("click", c["x"], c["y"])
    else:
        s.post("pointer", kind, c["x"], c["y"])


def navigation(opts, frames):
    with workspace("Menu.typ", SOURCE, opts, profile=PROFILE, files={"Next.typ": "= Next\n"}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(20, 6)
        base = s.post("state")
        source = s.selection()
        for n, (name, title) in enumerate((
                ("view.layout", "Layout"), ("menu.file", "File"), ("menu.edit", "Edit"),
                ("menu.view", "View"), ("menu.help", "Help"), ("build.options", "Build"),
                ("application.command_palette", "Commands"), ("window.color", "Window theme"))):
            point(s, name)
            drop = menu(s, title)
            assert len(s.post("windows")["windows"]) == 1 and drop["owner"] == base["owner"]
            if name in ("view.layout", "menu.file", "application.command_palette", "window.color"):
                shot(s, frames, name)
            if n % 2 == 0:
                point(s, "menu.item."+drop["selected"], "down")
            s.post("window", "deactivate")
            s.post("window", "activate")
            closed(s)
            s.post("pointer", "up", drop["bounds"][0]+20, drop["bounds"][1]+40)
            assert s.source() == SOURCE and s.selection() == source and prefs(s) == PROFILE
        point(s, "menu.file")
        point(s, "menu.view")
        menu(s, "View")
        point(s, "menu.view")
        closed(s)
        # App events, preview replies and other commands must continue to run.
        point(s, "view.layout")
        s.post("wait", "preview", 10000)
        s.key("cmd+2")
        closed(s)
        assert s.post("state")["chrome"]["layout"] == "Code"
        s.key("cmd+3")
        s.post("resize", 740, 580)
        point(s, "view.layout")
        menu(s, "Layout")
        shot(s, frames, "compact")
        point(s, "menu.item.view.code", "down")
        point(s, "menu.item.view.preview", "up")
        assert s.post("state")["chrome"]["layout"] == "Split"
        s.key("escape")
        s.post("open", str(s.path.with_name("Next.typ")))
        wait_for("next tab", lambda: s.focused("Next.typ"))
        other = s.post("state")["owner"]
        s.post("resize", 1512, 887)
        for _ in range(3):
            point(s, "view.layout")
            first = next(c for c in s.post("controls")["controls"] if c["name"] == "tabs.select" and c["hint"].endswith("Menu.typ"))
            s.post("click", first["x"], first["y"])
            closed(s)
            assert s.post("state")["owner"] == base["owner"] and s.source() == SOURCE
            s.key("cmd+shift+p")
            s.post("text", "Toggle line wrapping")
            assert menu(s, "Commands")["selected"] == "editor.line_wrap"
            s.key("ctrl+tab")
            closed(s)
            assert s.post("state")["owner"] == other and s.source() == "= Next\n"
        assert prefs(s) == PROFILE and s.path.read_text() == SOURCE
        print("PASS eight nonmodal menus, focus loss and late release, toolbar switching, preview replies, three document round trips", flush=True)


def settings(opts, frames):
    with workspace("Dropdown.typ", SOURCE, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.key("cmd+,")
        assert len(s.post("windows")["windows"]) == 2
        s.button("Dark theme")
        first = menu(s, "Dark theme")
        x, y, w, h = first["bounds"]
        ax, ay, aw, ah = first["anchor"]
        assert y >= ay+ah and abs(ax+aw-x-w) < 2
        shot(s, frames, "theme", True)
        s.post("wheel", 0, 450, x+20, y+110)
        assert menu(s, "Dark theme")["first"] > 0
        s.post("text", "Dracula")
        choice = menu(s, "Dark theme")
        assert choice["selected"] == "dracula"
        point(s, "menu.item.dracula", "down")
        s.post("window", "deactivate")
        s.post("window", "activate")
        closed(s)
        assert prefs(s) == PROFILE
        s.key("cmd+,")
        closed(s)
        s.button("Dark theme")
        s.button("Editor")
        assert s.post("settings")["group"] == "Editor"
        closed(s)
        s.button("Appearance")
        s.button("Dark theme")
        point(s, "menu.item.forest-dark")
        closed(s)
        wait_for("dark theme", lambda: s.post("frame")["frame"]["palette"] == "forest-dark")
        s.button("Effect fades toward")
        menu(s, "Effect fades toward")
        shot(s, frames, "blur", True)
        s.key("escape")
        closed(s)
        s.button("Effects")
        s.button("settings.editor.effects.enabled")
        s.button("settings.editor.effects.density")
        menu(s, "Effects")
        s.button("Appearance")
        closed(s)
        s.post("resize", 360, 280)
        s.button("settings.group")
        menu(s, "Sections")
        shot(s, frames, "sections", True)
        s.post("text", "TeX tools")
        s.key("enter")
        closed(s)
        assert s.post("settings")["group"] == "TeX tools"
        s.key("cmd+shift+p")
        closed(s)
        s.key("cmd+w")
        assert s.source() == SOURCE
        print("PASS Settings dropdown scroll, filter, app switch, interrupted press, direct category navigation, compact choice and key isolation", flush=True)


def palette(opts, frames):
    with workspace("Palette.typ", SOURCE, opts, profile={**PROFILE, "line_wrap": True}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(17, 6)
        sel = s.selection()
        s.key("cmd+shift+p")
        s.post("text", "no command with this name 984733")
        s.key("enter")
        assert menu(s, "Commands")["count"] == 0
        s.key("cmd+f")
        s.post("text", "WrAP")
        actions = [c for c in s.controls() if c.startswith("menu.item.")]
        assert len(actions) >= 2, actions
        s.key("cmd+a")
        s.post("text", "wrap")
        assert [c for c in s.controls() if c.startswith("menu.item.")] == actions
        first = menu(s, "Commands")["selected"]
        s.key("down")
        assert menu(s, "Commands")["selected"] != first
        s.key("up")
        assert menu(s, "Commands")["selected"] == first
        s.key("escape")
        for way in ("outside", "key", "click"):
            s.key("cmd+shift+p")
            s.post("text", "Toggle line wrapping")
            assert menu(s, "Commands")["selected"] == "editor.line_wrap"
            if way == "outside":
                s.post("click", 340, 280)
            elif way == "key":
                s.key("enter")
            else:
                point(s, "menu.item.editor.line_wrap")
            closed(s)
            assert prefs(s)["line_wrap"] == (way != "key")
            assert s.source() == SOURCE and s.selection() == sel
        start(s, opts)
        for commit in (False, True):
            s.key("cmd+shift+p")
            s.key("cmd+f")
            s.post("text", "Toggle comfy preview")
            assert menu(s, "Commands")["selected"] == "view.comfy_preview"
            if commit:
                shot(s, frames, "terminal")
            s.key("enter" if commit else "escape")
            closed(s)
            assert s.post("state")["pane"] == "Terminal" and prefs(s).get("comfy_text", False) == commit
        run(s, "printf 'menu-%s\\n' responsive")
        s.post("await", "menu-responsive", 5000)
        assert s.source() == SOURCE and s.selection() == sel
        print("PASS palette zero matches, case, arrow keys, outside cancel, one-shot keyboard and click actions, terminal focus and live PTY", flush=True)


def context(opts, frames):
    with workspace("Pointer.typ", SOURCE, opts, profile=PROFILE, files={"Second.typ": "= Another\n"}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("open", str(s.path.with_name("Second.typ")))
        wait_for("other tab", lambda: s.focused("Second.typ"))
        s.select(0, 5)
        s.post("context")
        first = menu(s, "Editor actions")
        assert first["action"] == "context"
        point(s, "context.edit.cut", "down")
        s.key("ctrl+shift+tab")
        wait_for("tab switch", lambda: s.focused("Pointer.typ"))
        closed(s)
        s.post("pointer", "up", first["bounds"][0]+20, first["bounds"][1]+17)
        assert s.source() == SOURCE
        s.key("ctrl+tab")
        wait_for("return", lambda: s.focused("Second.typ"))
        assert s.source() == "= Another\n" and s.selection() == [0, 5]
        s.post("context")
        point(s, "context.edit.cut", "down")
        point(s, "context.edit.copy", "up")
        point(s, "context.edit.cut", "up")
        menu(s, "Editor actions")
        assert s.source() == "= Another\n"
        point(s, "menu.file")
        menu(s, "File")
        s.post("context")
        menu(s, "Editor actions")
        s.post("resize", 640, 400)
        closed(s)
        s.key("shift+f10")
        menu(s, "Editor actions")
        s.key("end")
        final = menu(s, "Editor actions")
        assert final["selected"] == "edit.format"
        shot(s, frames, "context")
        s.key("home")
        assert menu(s, "Editor actions")["selected"] == "edit.cut"
        s.post("window", "deactivate")
        s.post("window", "activate")
        closed(s)
        assert s.source() == "= Another\n"
        print("PASS context keys, tab switch, stale presses, toolbar, resize, small window and focus change", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    frames = []
    navigation(opts, frames)
    context(opts, frames)
    settings(opts, frames)
    palette(opts, frames)
    frame_check(opts, frames, "menus")
