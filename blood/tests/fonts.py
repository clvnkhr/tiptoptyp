"""Select fonts in the real Settings menu, then inspect raw offscreen Metal rows."""
import argparse
import json
from pathlib import Path
import tempfile

from document import configure, workspace, opened, wait_for
from menus import menu, closed, point
from settings_search import prefs
from sticky import strip, scroll, units
from window_alignment import PROFILE, frame_check, pixels

TEXT = "= Ordinary title\nHello World!\n// comment\n" + "This is a sample line.\n" * 75


def capture(s, frames, label, settings=False):
    snap = s.post("snapshot")
    frames.append((dict(snap, label=label), s.post("controls")["controls"], "settings" if settings else ""))
    return snap


def open_picker(s, kind, compact=False):
    s.key("cmd+,")
    wait_for("Settings", lambda: s.focused("Settings"))
    if compact:
        s.post("resize", 360, 280)
    s.post("text", kind+"_font_family")
    s.key("return")
    name = "Editor font family" if kind == "code" else "Interface font family"
    assert menu(s, name)["count"] > 10
    assert not s.post("state")["modal"] and len(s.post("windows")["windows"]) == 2
    return name


def choose(s, frames, kind, family, compact=False):
    name = open_picker(s, kind, compact)
    if family.startswith(":"):
        s.key("home")
        if family == ":editor":
            s.key("down")
    else:
        s.post("text", family)
    assert menu(s, name)["selected"] == family
    capture(s, frames, "choose-"+kind+"-"+family.lstrip(":"), True)
    if compact:
        point(s, "menu.item."+family)
    else:
        s.key("return")
    wait_for("closed font menu", lambda: not s.menu_open(name))
    closed(s)
    if family == ":editor":
        wait_for("editor font for interface", lambda: prefs(s)["ui_font_monospace"])
    elif family == ":default":
        wait_for("cleared font", lambda: prefs(s).get(kind+"_font_family") is None)
        assert prefs(s)[kind+"_font_path"] is None and prefs(s)[kind+"_font_face_index"] == 0
    else:
        wait_for("selected font", lambda: prefs(s).get(kind+"_font_family") == family)
        assert Path(prefs(s)[kind+"_font_path"]).is_file()
        assert prefs(s)[kind+"_font_face_index"] >= 0
    s.key("cmd+w")
    wait_for("main editor", lambda: s.focused(s.path.name))


def painted(s, opts, frames, label):
    s.select(units(TEXT))
    assert not scroll(s, 0)
    img = pixels(opts.binary, capture(s, frames, label))
    box = s.controls()["source"]
    h = s.post("editor")["lineHeight"]
    source = strip(img, box, 0, 3*h)
    sidebar = strip(img, dict(x=96, y=160, width=180, height=160), 0, 80)
    assert scroll(s, 5*h)[0]["line"] == 1
    pinned = pixels(opts.binary, s.post("snapshot"))
    assert strip(pinned, box, 0, h) == strip(img, box, 0, h)
    scroll(s, 0)
    editor = s.post("editor")
    x = box["x"]-box["width"]/2 + editor["gutter"]
    y = box["y"]-box["height"]/2 + h*1.5
    for column in (0, 1, 5, 11, 3):
        at = len("= Ordinary title\n")+column
        if editor["proportional"]:
            s.select(at)
            expected = s.post("ime")["x"]
            s.select(0)
        else:
            expected = x+column*editor["cellWidth"]
        s.post("click", expected, y)
        assert s.selection() == [at, 0], (column, editor, s.selection())
    return source, sidebar


def shaped(opts, frames, renderer):
    line = "iiiiWWWW 🔥É\ta\u0301𝜋"
    src = line+"\n"+"W"*110+"\n"+"i"*165+"\n" + "Some more text.\n"*18
    profile = dict(PROFILE, code_font_family="Georgia")
    with workspace("Widths.typ", src, opts, profile=profile) as s:
        s.renderer(renderer)
        s.post("resize", 850, 630)
        box = s.controls()["source"]
        end = box["x"]+box["width"]/2
        xs = []
        for index in (*range(13), 14, 15):
            pos = units(line[:index])
            s.select(pos)
            c = s.post("ime")
            xs.append(c["x"])
            s.post("click", c["x"], c["y"]+6)
            assert s.selection() == [pos, 0], (c, index, s.selection())
        assert xs[5]-xs[4] > 2*(xs[1]-xs[0])
        wide = units(line)+1
        heights = set()
        for pos in range(wide, wide+111):
            s.select(pos)
            c = s.post("ime")
            heights.add(c["y"])
            assert c["x"] < end-2, (pos, c, end)
        assert len(heights) >= 5
        s.select(wide+111+30)
        assert s.post("ime")["y"] == max(heights)+s.post("editor")["lineHeight"]
        capture(s, frames, "natural-advances")
        assert s.source() == src
        print("PASS native caret stops at mixed-width letters, accent, astral character, tab and wrapped wide glyphs")


def check(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    frames = []
    with tempfile.TemporaryDirectory(prefix="ttt fonts ") as folder:
        root = Path(folder).resolve()
        path = root / "Font.typ"
        path.write_text(TEXT)
        (root / "prefs").mkdir()
        (root / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(PROFILE)}))
        with opened(path, opts, root) as s:
            s.renderer(renderer)
            original = painted(s, opts, frames, "original")
            name = open_picker(s, "code")
            assert menu(s, name)["selected"] == ":default"
            capture(s, frames, "installed", True)
            s.post("text", "Menlo")
            target = s.controls()["menu.item.Menlo"]
            s.post("pointer", "down", target["x"], target["y"])
            s.key("escape")
            s.post("pointer", "up", target["x"], target["y"])
            closed(s)
            assert prefs(s) == PROFILE
            s.key("cmd+w")
            choose(s, frames, "code", "Menlo")
            code = painted(s, opts, frames, "menlo")
            assert code[0] != original[0] and code[1] == original[1]
            assert not s.post("editor")["proportional"]
            choose(s, frames, "ui", "Georgia", True)
            both = painted(s, opts, frames, "menlo-and-georgia")
            assert both[0] == code[0] and both[1] != code[1]
            assert s.source() == TEXT
            print("PASS search, preview, interrupted press, keyboard and compact pointer selection, independent source and interface faces")
        with opened(path, opts, root) as s:
            s.renderer(renderer)
            assert painted(s, opts, frames, "restarted") == both
            choose(s, frames, "ui", ":editor")
            mono = painted(s, opts, frames, "same-family")
            assert mono[0] == code[0] and mono[1] not in (code[1], both[1])
            choose(s, frames, "ui", ":default")
            assert not prefs(s)["ui_font_monospace"]
            choose(s, frames, "code", "Georgia")
            proportional = painted(s, opts, frames, "proportional")
            assert s.post("editor")["proportional"]
            assert proportional[0] not in (original[0], code[0])
            choose(s, frames, "code", ":default")
            assert painted(s, opts, frames, "default-restored") == original
            assert s.source() == path.read_text() == TEXT
            print("PASS restart, use editor face, full reset, sticky ink and source hit testing across font changes")
    heavy = dict(PROFILE, code_font_weight=800, ui_font_weight=700)
    with workspace("Heavy.typ", TEXT, opts, profile=heavy) as s:
        s.renderer(renderer)
        weight = painted(s, opts, frames, "weights")
        assert weight[0] != original[0]
    with workspace("Heavy.typ", TEXT, opts, profile=PROFILE) as s:
        s.renderer(renderer)
        light = painted(s, opts, frames, "regular")
        assert weight[1] != light[1]
        print("PASS persisted editor and UI weights affect pixels")
    shaped(opts, frames, renderer)
    frame_check(opts, frames, "fonts")


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
