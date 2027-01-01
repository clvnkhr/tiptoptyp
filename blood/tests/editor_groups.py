"""Drive the Blood renderer, native inbox, group routing and saved sessions."""

import argparse
import json
from pathlib import Path
import tempfile

from document import configure, opened, workspace, wait_for
from menus import menu, closed
from assets import pdf_fixture

PREFS = {
    "auto_save": False,
    "ltex": {"enabled": False},
    "floating_status_history": False,
}
TEXT = (
    "= A day at the lake\n\nWe recorded the *wind* over the lake. ⛵\n\n$ E = m c^2 $\n\n"
    + "\n\n".join(
        f"== Entry {i}\n\nThe resonant frequency is $f_{i}$. A bright sky over the reservoir."
        for i in range(1, 31)
    )
)
NOTES = r"""\documentclass{article}
\begin{document}
\section{At the lake}
A proof of $E = mc^2$.
\end{document}
"""
OTHER = "= Foam\n\nThe water in front of us.\n"
FILES = {"Notes.tex": NOTES, "Foam.typ": OTHER}


def controls(s, prefix):
    return [r for r in s.post("controls")["controls"] if r["name"].startswith(prefix)]


def point(row):
    return row["x"], row["y"]


def between(pane):
    x, y, w, h = pane["body"]
    return x + w * 0.43, y + h * 0.37


def read(s):
    data = s.post("groups")
    tree = data["tree"]
    views = tree["groups"]
    state = s.post("state")
    tabs = {t["owner"]: t["name"] for t in state["chrome"]["tabs"]}
    if views:
        assert len(views) == len(tree["forks"]) + 1
        assert {t for g in views for t in g["tabs"]} == set(tabs)
        for g in views:
            assert len(set(g["tabs"])) == len(g["tabs"]) and g["selected"] in g["tabs"]
            if tree["active"] == g["id"]:
                assert g["selected"] == state["owner"]
        for p in data["panes"]:
            assert (
                next(g for g in views if g["id"] == p["id"])["selected"] == p["owner"]
            )
        assert tree["active"] in [p["id"] for p in data["panes"]]
    return tree, data["panes"], [[tabs[t] for t in g["tabs"]] for g in views]


def new(s, o):
    s.renderer("Tinymist" if o.interactive else "PDFium")
    s.post("resize", 1500, 840)
    s.trigger("view.code")
    s.key("cmd+backslash")
    t, p, files = read(s)
    assert files == [["Waves.typ"], ["Waves.typ"]] and t["active"] == p[1]["id"]


def duplicates(o):
    with workspace("Waves.typ", TEXT, o, FILES, PREFS) as s:
        new(s, o)
        t, p, _ = read(s)
        left, right = (b["id"] for b in p)
        s.post("wheel", 0, 420, *between(p[0]))
        t, p, _ = read(s)
        assert t["active"] == right and p[0]["scroll"] == 420 and p[1]["scroll"] == 0
        s.post("text", "🦆")
        t, p, _ = read(s)
        assert (
            p[0]["bytes"] == p[1]["bytes"] == len(TEXT.encode()) + 4
            and p[0]["revision"] == p[1]["revision"]
        )
        assert p[0]["selection"] == {"start": 0, "end": 0} and p[1]["selection"] == {
            "start": 2,
            "end": 2,
        }
        assert p[0]["scroll"] > 400 and p[1]["scroll"] == 0, p
        s.key("shift+f7")
        t, p, _ = read(s)
        assert t["active"] == left and p[0]["scroll"] > 400 and s.selection() == [0, 0]
        s.key("cmd+z")
        assert s.source() == TEXT
        s.select(7, 3)
        s.key("f7")
        s.select(0)
        s.post("text", "🌊")
        a, b = read(s)[1]
        assert (
            a["selection"] == {"start": 9, "end": 12} and b["selection"]["start"] == 2
        )
        if o.capture:
            s.snapshot("split-independent")
        s.key("cmd+w")
        assert (
            not read(s)[0]["groups"]
            and s.source() == "🌊" + TEXT
            and s.selection() == [9, 3]
        )
        s.key("cmd+z")
        assert s.source() == TEXT
        print(
            "PASS shared UTF-8 document, UTF-16 range rebasing, per-view scroll, undo and closing a dirty duplicate"
        )


def nested(o):
    with workspace(
        "Waves.typ", TEXT, o, FILES, PREFS, extra=("--ui-theme", "blood-dark")
    ) as s:
        new(s, o)
        s.post("open", str(s.path.parent / "Notes.tex"))
        s.key("cmd+alt+backslash")
        s.post("open", str(s.path.parent / "Foam.typ"))
        t, p, files = read(s)
        assert files == [
            ["Waves.typ"],
            ["Waves.typ", "Notes.tex"],
            ["Notes.tex", "Foam.typ"],
        ], files
        assert (
            p[0]["body"][2] == p[1]["body"][2] + 1 and p[2]["body"][1] > p[1]["body"][1]
        )
        assert len(controls(s, "split.group.")) == 2
        if o.capture:
            s.snapshot("split-nested")
        s.key("ctrl+tab")
        assert s.source() == NOTES
        s.key("ctrl+shift+tab")
        assert s.source() == OTHER
        s.button("group.tabs." + str(t["active"]))
        menu(s, "Group tabs")
        s.button("Notes.tex")
        assert s.source() == NOTES
        a = controls(s, "split.group.right")[0]
        b = controls(s, "split.group.down")[0]
        s.post("drag", *point(a), a["x"] - 123, a["y"])
        assert read(s)[1][0]["body"][2] == p[0]["body"][2] - 123
        s.post("drag", *point(b), b["x"], b["y"] + 97)
        assert read(s)[1][1]["body"][3] == p[1]["body"][3] + 97
        ratios = read(s)[0]["forks"]
        s.post("resize", 640, 400)
        s.trigger("view.split")
        assert len(read(s)[1]) < 3
        s.post("resize", 1500, 840)
        s.trigger("view.code")
        assert len(read(s)[1]) == 3 and read(s)[0]["forks"] == ratios
        print(
            "PASS nested horizontal and vertical layout, group-local tab cycling, overflow menu, resized split ratios and narrow recovery"
        )
        a = read(s)[1][0]
        x, y = a["body"][0] + a["gutter"] + 30, a["body"][1] + a["line"] * 2.5
        s.post("window", "down", "editor", x, y)
        wait_for(
            "focus inactive source",
            lambda: s.post("groups")["tree"]["active"] == a["id"],
        )
        s.post("window", "move", "editor", x + 64, y)
        s.post("window", "up", "editor", x + 64, y)
        wait_for("select across words", lambda: s.selection()[1] > 0)
        assert s.source() == TEXT
        s.post("text", "content")
        assert "content" in s.source()
        s.key("cmd+z")
        assert s.source() == TEXT
        s.post("window", "click", "editor", *between(read(s)[1][1]), "right")
        menu(s, "Editor actions")
        assert s.source() == NOTES
        s.key("escape")
        closed(s)
        s.key("cmd+ctrl+backslash")
        assert not read(s)[0]["groups"] and len(controls(s, "tabs.select")) == 3
        print(
            "PASS hidden native press, selection drag, edit, right-click focus, and join without duplicate tabs"
        )


def transfer(o):
    with workspace("Waves.typ", TEXT, o, FILES, PREFS) as s:
        new(s, o)
        for f in FILES:
            s.post("open", str(s.path.parent / f))
        t, p, original = read(s)
        assert original == [["Waves.typ"], ["Waves.typ", "Notes.tex", "Foam.typ"]]
        left, right = (b["id"] for b in p)

        def tab(group, index, part="tab"):
            return controls(s, f"group.{part}.{group}.")[index]

        start = point(tab(right, 1, "close"))
        target = point(tab(left, 0))
        for cancel in ("escape", "blur"):
            s.post("pointer", "down", *start)
            s.post("pointer", "move", *target)
            assert s.post("groups")["dragging"]
            if cancel == "blur":
                s.post("window", "deactivate")
                s.post("window", "activate")
            else:
                s.key("escape")
            s.post("pointer", "up", *target)
            assert not s.post("groups")["dragging"] and read(s)[2] == original
        dest = tab(right, 0)
        x, y = dest["x"] - 30, dest["y"]
        for phase, xy in (("down", start), ("move", (x, y)), ("up", (x, y))):
            s.post("window", phase, "editor", *xy)
        wait_for(
            "tab reorder from close button", lambda: read(s)[2][1][0] == "Notes.tex"
        )
        wait_for("reorder settles", lambda: not s.post("groups")["moving"])
        start = point(tab(right, 0, "pin"))
        for phase, xy in (("down", start), ("move", target), ("up", target)):
            s.post("pointer", phase, *xy, "alt")
        assert read(s)[2] == [
            ["Waves.typ", "Notes.tex"],
            ["Notes.tex", "Waves.typ", "Foam.typ"],
        ], read(s)
        assert not any(t["pinned"] for t in s.post("state")["chrome"]["tabs"])
        x, y = between(read(s)[1][0])
        s.post("pointer", "down", *point(tab(right, -1)))
        s.post("pointer", "move", x, y)
        assert s.post("groups")["dragging"]
        if o.capture:
            s.snapshot("split-transfer")
        s.post("pointer", "up", x, y)
        assert read(s)[2] == [
            ["Waves.typ", "Notes.tex", "Foam.typ"],
            ["Notes.tex", "Waves.typ"],
        ]
        assert s.source() == OTHER
        s.post("window", "click", "editor", *point(tab(left, -1)), "right")
        menu(s, "File actions")
        assert "context.tree.copy_path" in s.controls()
        assert "context.tree.open" not in s.controls() and "context.tree.window" in s.controls()
        if o.capture:
            s.snapshot("split-menu")
        s.button("Move to Next Group")
        assert read(s)[2] == [
            ["Waves.typ", "Notes.tex"],
            ["Notes.tex", "Waves.typ", "Foam.typ"],
        ]
        s.post("window", "click", "editor", *point(tab(left, 0)), "middle")
        wait_for("close inactive duplicate", lambda: read(s)[2][0] == ["Notes.tex"])
        assert s.source() == OTHER
        s.button(tab(left, 0, "close")["name"])
        assert not read(s)[0]["groups"] and s.source() == OTHER
        print(
            "PASS Escape and blur cancel, animated tab reorder, Option-copy, cross-group drag, context actions and closing final view"
        )


def mirrored_hints(o):
    source = '#set heading(numbering: "1.")\n= One <one>\n\nSee @one.\n'
    with workspace("Counters.typ", source, o, profile=PREFS) as s:
        s.renderer("Tinymist" if o.interactive else "PDFium")
        s.trigger("view.code")
        s.key("cmd+backslash")
        wait_for(
            "numbered hints in both panes",
            lambda: min(b["hints"] for b in read(s)[1]) > 0,
        )
        a, b = read(s)[1]
        assert a["hints"] == b["hints"]
        if o.capture:
            s.snapshot("split-labels")
        print("PASS label and reference hints in both copies")


def overflow(o):
    other = {f"Measurement-{i}.txt": f"Number {i}" for i in range(9)}
    other["Reference.pdf"] = pdf_fixture()
    with workspace("Waves.typ", TEXT, o, other, PREFS) as s:
        new(s, o)
        for name in list(other)[:-1]:
            s.post("open", str(s.path.parent / name))
        right = read(s)[0]["active"]
        prefix = f"group.tab.{right}."

        def names():
            return [Path(h["hint"]).name for h in controls(s, prefix)]

        tail = names()
        assert len(tail) < 10 and tail[-1] == "Measurement-8.txt"
        s.post("wheel", -1250, 0, *point(controls(s, prefix)[0]))
        assert names()[0] == "Waves.typ" and s.source() == "Number 8"
        s.post("wheel", 0, 800, *point(controls(s, prefix)[0]))
        assert names() == tail and s.source() == "Number 8"
        s.button(f"group.tabs.{right}")
        s.button("Waves.typ")
        assert names()[0] == "Waves.typ" and s.source() == TEXT
        s.post("open", str(s.path.parent / "Reference.pdf"))
        wait_for("file rendered", lambda: s.post("state")["assetPreview"]["painted"])
        s.key("shift+f7")
        assert s.source() == TEXT
        if o.capture:
            s.snapshot("split-reading")
        s.post("click", *between(read(s)[1][1]))
        wait_for("focus asset", lambda: s.post("state")["assetPreview"]["painted"])
        assert read(s)[0]["active"] == right
        print(
            "PASS local overflow scroll and hidden tab selection, PDF tab and returning to the editable group"
        )


def restore(o):
    with tempfile.TemporaryDirectory(prefix="ttt split session ") as folder:
        root = Path(folder).resolve()
        file = root / "Waves.typ"
        file.write_text(TEXT)
        (root / "Foam.typ").write_text(OTHER)
        (root / "prefs").mkdir()
        profile = root / "prefs/app.ron"
        profile.write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(PREFS)}))
        with opened(file, o, root) as s:
            new(s, o)
            s.post("open", str(root / "Foam.typ"))
            s.select(5, 2)
            s.key("shift+f7")
            s.select(8, 3)
            a = controls(s, "split.group.right")[0]
            s.post("drag", *point(a), a["x"] + 50, a["y"])
            s.post("wheel", 0, 392, *between(read(s)[1][0]))
            t, p, files = read(s)
            assert p[0]["scroll"] == 392 and t["active"] == p[0]["id"]
        saved = json.loads(
            json.loads(profile.read_text())["tiptoptyp.document_windows"]
        )[0]
        assert "editor_groups" in saved
        with opened(file, o, root, restore=True) as s:
            s.trigger("view.code")
            s.post("resize", 1500, 840)
            after, reopened, order = read(s)
            assert files == order and after["active"] == reopened[0]["id"]
            assert after["forks"][0]["ratio"] == t["forks"][0]["ratio"]
            assert reopened[0]["scroll"] == 392 and s.selection() == [8, 3], reopened
            s.key("f7")
            assert s.source() == OTHER and s.selection() == [5, 2]
            if o.capture:
                s.snapshot("split-restored")
        print(
            "PASS close and reopen process with both lists, focus, divider, reading positions and selections"
        )


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    duplicates(opts)
    nested(opts)
    transfer(opts)
    restore(opts)
    overflow(opts)
    mirrored_hints(opts)
