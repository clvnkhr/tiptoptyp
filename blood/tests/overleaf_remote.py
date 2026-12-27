"""Incoming changes must follow server identities without overwriting other files."""
import argparse
from document import configure, workspace, wait_for
from explorer import menu, name_item
from overleaf import PREFS, StorageFixture, connect, state, SOURCE, DOCUMENT
from overleaf_files import sync
from overleaf_queue import offline, reconnect


def rename(project, identity, name):
    with project._condition:
        project._entries[identity]["name"] = name
        project._emit("reciveEntityRename", identity, name)


def moved(s, title):
    def test():
        current = state(s)
        assert current["phase"] not in ("Offline", "Reconnecting"), current
        return s.focused(title)
    wait_for("incoming move to " + title, test)
    sync(s)


def exercise(opts):
    with StorageFixture(file_actions=True, preview_source="= Remote updates\n") as fixture:
        project = fixture.files
        with workspace("incoming.txt", "Local workspace\n", opts, profile=PREFS) as s:
            root = s.path.parent / "work"
            connect(s, fixture, root)
            menu(s, "", "folder")
            name_item(s, "New folder", "math")
            sync(s)
            folder = project.entry("math")["id"]
            s.post("open", str(root / "preview.typ"))
            s.trigger("tabs.use_for_preview")
            pin = s.post("state")["owner"]
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.post("open", str(root / "main.txt"))
            s.select(9, 6)
            owner = s.post("state")["owner"]
            actions = len(project.operations)
            rename(project, DOCUMENT, "article.txt")
            moved(s, "article.txt")
            assert not (root / "main.txt").exists() and (root / "article.txt").read_text() == SOURCE
            assert s.selection() == [9, 6] and s.post("state")["owner"] == owner
            with project._condition:
                project._entries[DOCUMENT]["parent"] = folder
                project._emit("reciveEntityMove", DOCUMENT, folder)
            wait_for("incoming move", lambda: (root / "math/article.txt").exists())
            sync(s)
            assert not (root / "article.txt").exists()
            assert s.selection() == [9, 6]
            s.replace("Unsaved 🌿\n")
            s.select(1, 3)
            private = root / "math/.private"
            private.write_text("Local notes")
            rename(project, folder, "appendix")
            wait_for("folder moved", lambda: (root / "appendix/article.txt").exists())
            sync(s)
            assert s.post("state")["owner"] == owner and s.selection() == [1, 3] and s.source() == "Unsaved 🌿\n"
            assert (root / "appendix/article.txt").read_text() == SOURCE
            assert private.read_text() == "Local notes" and not (root / "appendix/.private").exists()
            s.key("cmd+s")
            sync(s)
            assert project.source(DOCUMENT) == "Unsaved 🌿\n"
            offline(s)
            rename(project, DOCUMENT, "revised.txt")
            with project._condition:
                project._entries[DOCUMENT]["source"] = "Latest contents\n"
            reconnect(s)
            wait_for("fresh remote source", lambda: s.focused("revised.txt") and s.source() == "Latest contents\n")
            s.key("cmd+z")
            assert s.source() == "Latest contents\n"
            assert not (root / "appendix/article.txt").exists()
            assert s.post("state")["owner"] == owner
            assert s.post("state")["chrome"]["preview_owner"] == pin
            mine = root / "appendix/occupied.txt"
            mine.write_text("Personal working file\n")
            rename(project, DOCUMENT, "occupied.txt")
            wait_for("refuse occupied destination", lambda: state(s)["phase"] in ("Offline", "Reconnecting"))
            assert mine.read_text() == "Personal working file\n" and s.source() == "Latest contents\n"
            assert (root / "appendix/revised.txt").read_text() == "Latest contents\n"
            assert len(project.operations) == actions
            print("PASS remote rename, move and folder rename, stable selections and drafts, fresh source on reconnect, destination conflict")


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
