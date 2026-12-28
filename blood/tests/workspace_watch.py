"""Real macOS file and workspace notifications in isolated Blood windows."""
import argparse
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import time

from document import configure, opened, wait_for, workspace
from explorer import target
from reload import replace_file
from tab_strip import chrome, order

PREFS = {"auto_save": False, "ltex": {"enabled": False}, "tinymist_configuration": {"formatterMode": "disable"}}
MAIN = '= Measurements\n\n#include "chapters/part.typ"\n'


def watch(s):
    v = s.post("watch")["watch"]
    assert v["live"], v
    return v


def preview(s, count):
    return s.post("state")["preview"]["count"] == count and not watch(s)["pending"]


def nested(opts):
    files = {"chapters/part.typ": "First.\n", "paper.md": "Note."}
    with workspace("Desk.typ", MAIN, opts, files=files, profile=PREFS) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        folder = s.path.parent
        part = folder / "chapters/part.typ"
        assert preview(s, 1) and target(s, "paper.md")
        first = watch(s)
        rev = s.post("source")["revision"]
        for n in (2, 1, 2, 1):
            replace_file(part, "First.\n" + ("#pagebreak()\nSecond.\n" if n == 2 else ""))
            wait_for(f"{n} pages after a nested edit", lambda: preview(s, n), 15)
            assert s.source() == MAIN and s.post("source")["revision"] == rev
            assert not chrome(s)["tabs"][0]["dirty"] and watch(s)["ticket"] == first["ticket"]
        if opts.capture:
            s.snapshot("unopened")
        (folder / "paper.md").rename(folder / "journal.md")
        wait_for("refresh visible files", lambda: target(s, "journal.md") and not target(s, "paper.md"))
        (folder / "journal.md").unlink()
        wait_for("remove visible file", lambda: not target(s, "journal.md"))
        (folder / "appendix").mkdir()
        wait_for("empty folder", lambda: target(s, "appendix"))
        wait_for("settled", lambda: not watch(s)["pending"])
        time.sleep(0.5)
        stable = watch(s)
        for name in (".git", "target", ".tiptoptyp", "prefs"):
            path = folder / name / "ignored.typ"
            path.parent.mkdir(exist_ok=True)
            path.write_text("Ignored.")
        time.sleep(0.8)
        assert watch(s) == stable, (stable, watch(s))
        assert s.path.read_text() == MAIN and s.source() == MAIN
    print("PASS unopened included file changes page count four times, live Explorer, ignored paths and stable source", flush=True)


def follow(opts):
    source = "= Title\n\nBody.\n"
    with workspace("Moved.typ", source, opts, profile=PREFS) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        initial = chrome(s)["tabs"][0]["owner"]
        s.replace(source + "🍎 draft.\n")
        s.select(2, 5)
        new = s.path.with_name("Renamed 🍎.typ")
        s.path.rename(new)
        wait_for("rename with dirty editor", lambda: order(s) == [new.name])
        assert s.source() == source + "🍎 draft.\n" and s.selection() == [2, 5]
        assert chrome(s)["tabs"][0]["owner"] == initial and not s.path.exists()
        if opts.capture:
            s.snapshot("renamed")
        s.key("cmd+s")
        wait_for("save to renamed path", lambda: new.read_text() == source + "🍎 draft.\n")
        assert not s.path.exists()
        # Some editors move the old version aside then immediately create a replacement.
        backup = new.with_suffix(".bak.typ")
        new.rename(backup)
        new.write_text("Replacement.\n")
        wait_for("replacement wins over backup", lambda: s.source() == "Replacement.\n")
        assert order(s) == [new.name] and backup.read_text() == source + "🍎 draft.\n"
        replace_file(new, "Second replacement.\n")
        wait_for("renewed file descriptor", lambda: s.source() == "Second replacement.\n")
        new.rename(s.path)
        wait_for("second rename", lambda: order(s) == [s.path.name])
        assert chrome(s)["tabs"][0]["owner"] == initial
    print("PASS dirty rename preserves owner, selection and destination, backup replacement and repeat observation", flush=True)


def roots(opts):
    with TemporaryDirectory(prefix="ttt root ") as base:
        base = Path(base).resolve()
        root = base / "Initial"
        (root / "child").mkdir(parents=True)
        (root / "Main.typ").write_text("Main.\n")
        (root / "child" / "Part.typ").write_text("Part.\n")
        (base / "prefs").mkdir()
        (base / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(PREFS)}))
        with opened(root / "Main.typ", opts, base) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.trigger("tabs.use_for_preview")
            s.post("open", str(root / "child" / "Part.typ"))
            wait_for("second tab", lambda: s.focused("Part.typ"))
            s.replace("Part.\nNew.\n")
            initial = [t["owner"] for t in chrome(s)["tabs"]]
            (root / "child").rename(root / "folder")
            wait_for("moved containing folder", lambda: Path(chrome(s)["tabs"][1]["path"]).parent.name == "folder")
            for name in ("Renamed", "Revised"):
                previous = watch(s)
                end = base / name
                root.rename(end)
                wait_for("root move " + name, lambda: Path(chrome(s)["root"]).name == name and watch(s)["live"])
                assert watch(s)["ticket"] != previous["ticket"]
                tabs = chrome(s)["tabs"]
                assert [t["owner"] for t in tabs] == initial and chrome(s)["preview_owner"] == initial[0]
                assert all(Path(t["path"]).resolve().is_relative_to(end) for t in tabs)
                assert s.source() == "Part.\nNew.\n" and tabs[1]["dirty"]
                root = end
            s.key("cmd+s")
            wait_for("save after folder rename", lambda: (root / "folder/Part.typ").read_text() == "Part.\nNew.\n")
            other = base / "Other"
            other.mkdir()
            (other / "Other.typ").write_text("Other.\n")
            s.post("open", str(other))
            wait_for("switched workspace", lambda: Path(chrome(s)["root"]).name == "Other")
            s.post("open", str(other / "Other.typ"))
            wait_for("new document", lambda: s.focused("Other.typ"))
            ticket = watch(s)
            replace_file(root / "folder/Part.typ", "Old root.\n")
            (root / "Main.typ").rename(root / "Old.typ")
            time.sleep(0.7)
            assert watch(s)["epoch"] == ticket["epoch"] and not target(s, "Old.typ")
            assert s.source() == "Other.\n" and order(s) == ["Other.typ"]
    print("PASS moved subdirectory, two root renames with pinned preview, saved draft and retired subscriptions", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    nested(options)
    follow(options)
    roots(options)
