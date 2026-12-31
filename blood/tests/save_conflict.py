"""Blood UI save conflict journey. Private windows, private input, real files."""
import argparse

from document import configure, wait_for, workspace
from reload import replace_file


BASE = "= Observations\n\nThe first result is stable.\n\n== Measurement\n\nDuration is 17 days.\n\n== Notes\n\n" + "".join(
    f"Notebook {i}\n\n" for i in range(80)
) + "Follow-up pending.\n"
EDITOR = BASE.replace("first result", "first estimate 🍊")
DISK = BASE.replace("17 days", "21 days").replace("pending", "complete")
MERGED = DISK.replace("first result", "first estimate 🍊")
PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "git_diff_style": "SideBySide"}


def opened(opts, name, base=BASE):
    return workspace(name + ".typ", base, opts, profile=PROFILE,
                     extra=("--ui-theme", "forest-dark" if not opts.interactive else "ocean-light"))


def info(s):
    return s.post("merge")["merge"]


def modal(s):
    return s.post("state")["modal"]


def check(s, editor, disk, dirty):
    wait_for("back to editor", lambda: not modal(s))
    assert s.source() == editor and s.path.read_bytes() == disk.encode(), (s.source()[:100], s.path.read_bytes()[:100])
    assert s.post("state")["chrome"]["tabs"][0]["dirty"] == dirty


def review(s):
    s.key("cmd+s")
    wait_for("disk review", lambda: s.focused("has changed on disk"))
    assert {"Use Disk Version", "Keep Editor Version", "Edit Merge", "Cancel", "Save a copy"} <= s.controls().keys()
    return info(s)


def start(s, opts, disk=DISK, editor=EDITOR):
    s.renderer("Tinymist" if opts.interactive else "PDFium")
    s.replace(editor)
    replace_file(s.path, disk)
    return review(s)


def compare(opts):
    with opened(opts, "Conflict") as s:
        m = start(s, opts)
        assert m["draft"] == MERGED and m["split"] and not m["manual"] and m["changes"] == 3, m
        if opts.capture:
            s.snapshot("save-conflict")
        s.post("wheel", 0, .25)
        partial = info(s)
        assert abs(partial["top"] - m["top"] - .25) < .01 and partial["first"] == m["first"]
        assert partial["draft"] == m["draft"]
        s.button("review.previous")
        assert info(s)["first"] > 60
        s.key("right")
        assert info(s)["first"] < 5
        s.button("review.style")
        assert not info(s)["split"]
        s.post("resize", 432, 500)
        if opts.capture:
            s.snapshot("narrow")
        s.post("resize", 1060, 640)
        s.key("escape")
        check(s, EDITOR, DISK, True)
        review(s)
        s.button("Use Disk Version")
        check(s, DISK, DISK, False)
        s.key("cmd+z")
        check(s, EDITOR, DISK, True)
        s.key("cmd+shift+z")
        check(s, DISK, DISK, False)
        replace_file(s.path, BASE)
        wait_for("automatic reload", lambda: s.source() == BASE)
        check(s, BASE, BASE, False)
    print("PASS conflict cancellation, comparison, navigation, verified disk, undo and clean reload", flush=True)


def edit(opts):
    with opened(opts, "Merge") as s:
        start(s, opts)
        s.button("Edit Merge")
        s.post("select", 0, 0)
        s.post("text", "Draft\n")
        assert info(s)["draft"] == "Draft\n" + MERGED
        s.key("cmd+z")
        assert info(s)["draft"] == MERGED
        s.key("cmd+shift+z")
        assert info(s)["draft"] == "Draft\n" + MERGED
        s.post("wheel", 0, 650)
        s.button("Compare Versions")
        assert not info(s)["editing"]
        s.button("Edit Merge")
        if opts.capture:
            s.snapshot("merge-draft")
        assert s.path.read_text() == DISK and info(s)["draft"] == "Draft\n" + MERGED
        s.button("Save Merge")
        check(s, "Draft\n" + MERGED, "Draft\n" + MERGED, False)
        s.key("cmd+z")
        check(s, EDITOR, "Draft\n" + MERGED, True)
        s.key("cmd+s")
        wait_for("new baseline", lambda: s.path.read_text() == EDITOR)
        check(s, EDITOR, EDITOR, False)
    print("PASS three-way merge, independent draft history and selection, round-trip and reviewed save baseline", flush=True)


def race(opts):
    with opened(opts, "Repeated", "A 💡 B") as s:
        m = start(s, opts, "A 💡 Y", "A 💡 X")
        assert m["manual"] and "Save Merge" not in s.controls()
        s.button("Edit Merge")
        assert "Save Merge" not in s.controls()
        s.key("cmd+a")
        s.post("paste", "A 💡 XY")
        assert info(s)["draft"] == "A 💡 XY"
        replace_file(s.path, "A 💡 Z")
        s.button("Save Merge")
        wait_for("updated review", lambda: s.focused("has changed on disk") and not info(s)["editing"])
        m = info(s)
        assert m["draft"] == "A 💡 XY" and not m["editing"] and "Save Merge" not in s.controls(), m
        if opts.capture:
            s.snapshot("merge-stale")
        s.key("escape")
        check(s, "A 💡 X", "A 💡 Z", True)
        review(s)
        replace_file(s.path, "Latest")
        s.button("Use Disk Version")
        wait_for("disk recheck", lambda: s.focused("has changed on disk"))
        s.key("escape")
        check(s, "A 💡 X", "Latest", True)
        review(s)
        replace_file(s.path, "Last minute")
        s.button("Keep Editor Version")
        wait_for("save recheck", lambda: s.focused("has changed on disk"))
        assert s.path.read_text() == "Last minute"
        s.button("Keep Editor Version")
        check(s, "A 💡 X", "A 💡 X", False)
    print("PASS overlap blocks untouched drafts, changed disk expires all three choices, edited draft recovery and retry", flush=True)


def destinations(opts):
    with opened(opts, "Recreate") as s:
        s.replace(EDITOR)
        s.path.unlink()
        s.key("cmd+s")
        wait_for("recreate choice", lambda: s.focused("is missing"))
        s.button("Cancel")
        assert not s.path.exists() and s.source() == EDITOR
        s.key("cmd+s")
        wait_for("recreate choice", lambda: s.focused("is missing"))
        s.button("Recreate")
        check(s, EDITOR, EDITOR, False)
        replace_file(s.path, DISK)
        wait_for("rebound after recreation", lambda: s.source() == DISK)
        s.replace(EDITOR)
        replace_file(s.path, BASE)
        review(s)
        s.button("Save a copy")
        wait_for("copy", lambda: s.focused("Save as"))
        copy = s.path.with_name("Copy.typ")
        s.key("cmd+a")
        s.post("paste", str(copy))
        s.button("Save")
        wait_for("saved copy", lambda: s.focused(copy.name))
        check(s, EDITOR, BASE, False)
        assert copy.read_text() == EDITOR
    print("PASS missing-file cancellation, explicit recreation, renewed observation and save a copy", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    compare(options)
    edit(options)
    race(options)
    destinations(options)
