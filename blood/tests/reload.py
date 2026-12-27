"""Exercise disk changes through hidden Blood UI windows and disposable files."""
import argparse
import time
from document import configure, workspace, wait_for

START = "= First\nOriginal.\n"
EDITED = "= Second\nUpdated by another program.\n"
PREFS = {"ltex": {"enabled": False}}


def replace_file(path, body):
    next_file = path.with_name(path.name + ".next")
    next_file.write_text(body)
    next_file.replace(path)


def reload(opts):
    with workspace("reload.typ", START, opts, profile=PREFS) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(4)
        before = s.post("source")["revision"]
        s.path.write_text(EDITED)
        wait_for("in-place write", lambda: s.source() == EDITED, timeout=4)
        assert s.selection() == [4, 0]
        assert s.post("source")["revision"] > before
        for cycle in range(3):
            next_text = f"= Pass {cycle}\nFrom another editor.\n"
            replace_file(s.path, next_text)
            wait_for("atomic save", lambda: s.source() == next_text)
            s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.path.unlink()
        time.sleep(0.35)
        assert s.source() == next_text and not s.path.exists()
        s.path.write_text(START)
        wait_for("recreated source", lambda: s.source() == START)
    print("PASS external writes, repeated replacements, deletion and recovery", flush=True)


def protected(opts):
    # Make an automatic save eligible during a conflicting external write.
    with workspace("protected.txt", "Original", opts, extra=("--autosave",),
                   profile={"auto_save": True, "auto_save_delay_ms": 500}) as s:
        s.replace("Private edit")
        replace_file(s.path, "Other editor")
        wait_for("external change notice", lambda: "changed on disk" in s.post("state")["chrome"]["status"])
        time.sleep(0.65)
        assert s.path.read_text() == "Other editor" and s.source() == "Private edit"
        s.key("cmd+s")
        wait_for("Save conflict", lambda: s.focused("has changed on disk"))
        s.button("Cancel")
        assert s.source() == "Private edit" and s.path.read_text() == "Other editor"
        replace_file(s.path, "Private edit")
        wait_for("dirty flag clears after matching save", lambda: not s.post("state")["chrome"]["tabs"][0]["dirty"])
        s.replace("Saved through the editor")
        s.key("cmd+s")
        wait_for("save on disk", lambda: s.path.read_text() == "Saved through the editor")
        before = s.post("source")["revision"]
        time.sleep(0.4)
        assert s.post("source")["revision"] == before
        replace_file(s.path, "After local save")
        wait_for("observer after editor save", lambda: s.source() == "After local save")
    print("PASS conflicting automatic and explicit saves, same-content recovery and local save echo", flush=True)


def ownership(opts):
    with workspace("a.txt", "alpha", opts, files={"b.txt": "bravo"}) as s:
        other = s.path.with_name("b.txt")
        s.post("open", str(other))
        wait_for("B active", lambda: s.source() == "bravo")
        replace_file(s.path, "changed in background")
        wait_for("background reload", lambda: "Reloaded a.txt" in s.post("state")["chrome"]["status"])
        assert s.source() == "bravo"
        replace_file(other, "departure")
        s.trigger("file.close_tab")
        wait_for("active tab", lambda: s.source() == "changed in background")
        replace_file(other, "new incarnation")
        s.post("open", str(other))
        wait_for("new active tab", lambda: s.source() == "new incarnation")
        for n in range(18):
            replace_file(other, f"rapid update {n}")
        wait_for("latest revision", lambda: s.source() == "rapid update 17")
        time.sleep(0.45)
        assert s.source() == "rapid update 17"
        s.trigger("file.close_tab")
        assert s.source() == "changed in background"
    print("PASS background tab reload, close, reopen, rapid replacements and owner isolation", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    reload(options)
    protected(options)
    ownership(options)
