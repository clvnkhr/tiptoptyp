"""Explorer and real browser file acknowledgements on a disposable project."""
import argparse
from document import configure, workspace, wait_for
from explorer import menu, name_item
from overleaf import PREFS, StorageFixture, connect, edit, form, phase
from overleaf_sync import SOURCE


def sync(s):
    reply = s.post("wait", "overleaf", 18000)["overleaf"]
    assert reply["phase"] == "Connected" and not reply["message"] and not reply["conflicts"], reply


def remove(s, label, cancel=False):
    menu(s, label, "trash")
    wait_for("remote delete approval", lambda: s.focused("from Overleaf"))
    s.button("Cancel" if cancel else "Delete from Overleaf")
    sync(s)


def exercise(opts):
    with StorageFixture(file_actions=True, preview_source="= A shared paper\n") as fixture:
        project = fixture.files
        with workspace("entrance.txt", "Local workspace\n", opts, profile=PREFS) as s:
            root = s.path.parent / "working"
            connect(s, fixture, root)
            menu(s, "preview.typ", "pin")
            wait_for("pinned .typ", lambda: s.focused("preview.typ"))
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            pin = s.post("state")["owner"]
            menu(s, "", "folder")
            name_item(s, "New folder", "chapters")
            sync(s)
            assert project.entry("chapters")["kind"] == "folder" and (root / "chapters").is_dir()
            # Cross the browser's 6 MiB threshold so both transfer directions
            # exercise the acknowledged chunk protocol and the final remainder.
            payload = bytes(range(256))*25000 + b"final"
            attachment = s.path.parent / "plot.bin"
            attachment.write_bytes(payload)
            menu(s, "chapters", "upload")
            name_item(s, "Open", attachment)
            sync(s)
            saved = project.entry("chapters/plot.bin")
            assert saved["kind"] == "file" and saved["bytes"] == payload
            assert attachment.read_bytes() == (root / "chapters/plot.bin").read_bytes() == payload
            assert not any(p.name.startswith("ttt-upload-") for p in (root / "chapters").iterdir())
            menu(s, "", "new")
            name_item(s, "New document", "math.txt")
            sync(s)
            assert s.focused("math.txt") and s.source() == ""
            primary = project.entry("math.txt")["id"]
            source = "Finite sums ∑ and products ∏.\n"
            edit(s, source)
            sync(s)
            assert project.source(primary) == (root / "math.txt").read_text() == source
            menu(s, "math.txt", "duplicate")
            sync(s)
            duplicate = project.entry("math copy.txt")["id"]
            assert duplicate != primary and project.source(duplicate) == s.source() == source
            owner = s.post("state")["owner"]
            menu(s, "math copy.txt", "rename")
            name_item(s, "Rename", "notes.txt")
            sync(s)
            assert s.focused("notes.txt") and s.post("state")["owner"] == owner
            assert project.entry("notes.txt")["id"] == duplicate and not (root / "math copy.txt").exists()
            menu(s, "notes.txt", "move")
            name_item(s, "Choose folder", root / "chapters")
            sync(s)
            assert (root / "chapters/notes.txt").read_text() == source
            assert project.entry("chapters/notes.txt")["id"] == duplicate
            assert s.post("state")["owner"] == owner and s.source() == source
            menu(s, "chapters", "rename")
            name_item(s, "Rename", "appendices")
            sync(s)
            assert (root / "appendices/notes.txt").read_text() == source
            assert s.post("state")["owner"] == owner and s.source() == source
            edit(s, "Independent\n")
            sync(s)
            assert project.source(duplicate) == "Independent\n" and project.source(primary) == source
            remove(s, "math.txt", True)
            assert project.source(primary) == source
            remove(s, "math.txt")
            assert project.entry("math.txt") is None and not (root / "math.txt").exists()
            remove(s, "appendices")
            assert project.entry("appendices") is None and not (root / "appendices").exists()
            backup = root / ".tiptoptyp/overleaf-sync/removed"
            assert next(backup.rglob("math.txt")).read_text() == source
            assert next(backup.rglob("plot.bin")).read_bytes() == payload
            assert next(backup.rglob("notes.txt")).read_text() == "Independent\n"
            assert fixture.source == SOURCE
            assert [t["owner"] for t in s.post("state")["chrome"]["tabs"] if t["pinned"]] == [pin]
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            if opts.capture:
                s.snapshot("Overleaf Explorer")
            form(s)
            s.button("Disconnect")
            phase(s, "Offline")
            print("PASS remote create, chunked binary upload and download, acknowledged edit, duplicate, rename, move, nested rebind, deletion approval, local backups and retained preview", flush=True)


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
