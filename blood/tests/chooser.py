"""Drive the shared dialog pointer and IME paths without opening a Finder window."""
import argparse

from document import configure, workspace, wait_for
from window_alignment import PROFILE


PAPER = "= Energy\n\nThe heat equation.\n"
CONTENTS = {
    "chapters/introduction.typ": "= Introduction",
    "chapters/main.typ": "Chapter",
    "figures/temperature.svg": "<svg/>",
    "conductivity.csv": "day,t\n1,298\n",
    "energy.en.typ": PAPER,
    "notes.md": "# Ideas\n",
    "references.bib": "@book{Fourier}\n",
    "report.pdf": b"%PDF",
    "solution.tex": "\\section{Solution}\n",
}
BASE = "Research/Manuscripts/Heat equation"


def files():
    entries = {f"{BASE}/{k}": value for k, value in CONTENTS.items()}
    entries.update({f"archive/draft{i:02}.txt": "Old notes" for i in range(36)})
    return entries


def browser(s):
    return s.post("chooser")["chooser"]


def field(s):
    return s.post("ime")


def trigger(s, key, title):
    s.key(key)
    wait_for(title, lambda: s.focused(title))
    assert field(s)["enabled"]


def project(s):
    for name in BASE.split("/"):
        s.button(name)
        assert browser(s)["directory"] == name


def save(opts):
    profile = {**PROFILE, "interface_theme": "Dark" if opts.interactive else "Light"}
    with workspace("energy.en.typ", PAPER, opts, files(), profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        trigger(s, "cmd+shift+s", "Save as")
        assert field(s)["selection"] == [0, 9]
        s.post("text", "Forecast")
        s.key("cmd+z")
        assert field(s)["selection"] == [0, 9]
        project(s)
        s.post("text", "Forecast")
        assert field(s)["selection"] == [8, 8]
        if opts.capture:
            s.snapshot("Save in project")
        s.key("down")
        assert browser(s)["selected"] == "chapters" and not field(s)["enabled"]
        s.key("right")
        assert browser(s)["directory"] == "chapters" and field(s)["enabled"]
        s.button("ancestor.1")
        assert browser(s)["directory"] == "Heat equation"
        s.key("tab")
        s.key("down")
        assert browser(s)["selected"] == "figures"
        s.key("enter")
        assert browser(s)["directory"] == "figures"
        s.key("cmd+up")
        assert browser(s)["directory"] == "Heat equation"
        dest = s.path.parent / BASE / "Forecast.typ"
        s.button("Save")
        wait_for("saved new name", lambda: dest.exists() and s.focused("Forecast.typ"))
        assert dest.read_text() == PAPER and s.path.read_text() == PAPER

        trigger(s, "cmd+shift+s", "Save as")
        existing = dest.with_name("notes.md")
        original = existing.read_text()
        s.key("cmd+a")
        s.post("paste", str(existing))
        s.button("Save")
        wait_for("overwrite choices", lambda: "Overwrite" in s.controls())
        assert s.focused("notes.md already exists")
        assert "Compare" in s.controls() and "Save a copy" in s.controls()
        if opts.capture:
            s.snapshot("Keep existing file")
        s.button("Cancel")
        assert existing.read_text() == original and dest.read_text() == PAPER
        print("PASS editable stem, preserved extension, nested and ancestor navigation, saved contents and overwrite cancellation", flush=True)


def unicode(opts):
    name = "Wiii源α🌊"
    with workspace("Energy.typ", PAPER, opts, files(), PROFILE) as s:
        trigger(s, "cmd+shift+s", "Save as")
        s.post("text", name)
        measured = {}
        for pos in (0, 1, 2, 4, 5, 6, 8, 12):
            s.select(pos)
            measured[pos] = field(s)["x"]
        assert measured[1] - measured[0] > measured[2] - measured[1] + 2, measured
        box = s.controls()["field"]
        y = box["y"]
        s.post("click", measured[4], y)
        assert field(s)["selection"] == [4, 4]
        s.post("click", measured[8], y, "shift")
        assert field(s)["selection"] == [4, 8]
        s.post("pointer", "down", measured[0], y)
        s.post("pointer", "move", measured[2], y)
        assert field(s)["selection"] == [0, 2]
        s.post("pointer", "up", measured[4], y)
        s.key("cmd+c")
        assert s.post("clipboard")["clipboard"] == "Wiii"
        s.post("drag", measured[8], y, measured[5], y)
        assert field(s)["selection"] == [5, 8]
        s.post("preedit", "海洋", 3)
        assert field(s)["composing"] and field(s)["selection"] == [5, 8]
        if opts.capture:
            s.snapshot("Candidate filename")
        s.post("commit", "海")
        assert not field(s)["composing"] and field(s)["selection"] == [6, 6]
        s.key("cmd+a")
        s.key("cmd+c")
        assert s.post("clipboard")["clipboard"] == "Wiii源海.typ"
        s.key("cmd+z")
        s.key("cmd+a")
        s.key("cmd+c")
        assert s.post("clipboard")["clipboard"] == name + ".typ"
        s.post("preedit", "試", 3)
        s.key("escape")
        assert s.source() == PAPER and not (s.path.parent / (name + ".typ")).exists()
        print("PASS measured field hits, Shift-click, bidirectional drag, CJK preedit, surrogate pairs, one-step undo and dismissal", flush=True)


def browse(opts):
    with workspace("Energy.typ", PAPER, opts, files(), {**PROFILE, "interface_theme": "Dark"}) as s:
        trigger(s, "cmd+o", "Open")
        s.button("archive")
        s.key("up")
        row = browser(s)
        assert row["selected"] == "draft35.txt" and row["first"] + row["visible"] == 36
        s.key("pageup")
        assert browser(s)["selected"] == f'draft{35-row["visible"]:02}.txt'
        s.key("home")
        assert browser(s)["selected"] == "draft00.txt"
        s.key("left")
        project(s)
        s.key("down")
        if opts.capture:
            s.snapshot("Open in project")
        s.post("resize", 320, 180)
        assert browser(s)["visible"] == 1
        s.key("end")
        assert browser(s)["selected"] == "solution.tex"
        if opts.capture:
            s.snapshot("Narrow chooser")
        s.key("home")
        # Do not deliver a pending mouse release to the same row after
        # its window has resized, even if the old coordinates still fit.
        row = s.controls()["file"]
        s.post("pointer", "down", row["x"], row["y"])
        s.post("resize", 340, 180)
        s.post("pointer", "up", row["x"], row["y"])
        assert browser(s)["directory"] == "Heat equation"
        s.key("right")
        assert browser(s)["directory"] == "chapters"
        s.post("resize", 720, 410)
        s.key("down")
        s.key("enter")
        wait_for("opened chapter", lambda: s.focused("introduction.typ"))
        assert s.source() == CONTENTS["chapters/introduction.typ"]
        s.trigger("file.change_workspace_root")
        wait_for("choose folder", lambda: s.focused("Choose folder"))
        if browser(s)["directory"] != "Heat equation":
            if browser(s)["directory"] == "chapters":
                s.button("parent")
            else:
                project(s)
        assert browser(s)["available"] == 2
        s.key("up")
        assert browser(s)["selected"] == "figures"
        s.key("down")
        assert browser(s)["selected"] == "figures"
        s.key("escape")
        assert s.source() == CONTENTS["chapters/introduction.typ"]
        print("PASS page and boundary navigation, resizing, folder-only filtering and opening a nested source", flush=True)


if __name__ == "__main__":
    args = configure(argparse.ArgumentParser())
    save(args)
    unicode(args)
    browse(args)
