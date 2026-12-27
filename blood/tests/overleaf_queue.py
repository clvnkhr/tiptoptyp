"""Offline file operations retain the original until a checked server receipt."""
import argparse
import json
from document import configure, workspace, wait_for
from explorer import menu, name_item
from overleaf import PREFS, StorageFixture, connect, form, phase, state, SOURCE
from overleaf_files import sync


def offline(s):
    form(s)
    s.button("Disconnect")
    phase(s, "Offline")


def reconnect(s):
    form(s)
    s.button("Reconnect")
    result = s.post("wait", "overleaf", 30000)["overleaf"]
    assert result["phase"] == "Connected", result
    return result


def pending(s, count):
    r = s.post("wait", "overleaf", 30000)["overleaf"]
    assert r["phase"] == "Offline" and r["file_changes"] == count, r


def remove(s, path):
    menu(s, path, "trash")
    wait_for("delete confirmation", lambda: s.focused("from Overleaf"))
    s.button("Delete from Overleaf")


def review(s, decision):
    s.button("Review queued change…")
    wait_for("review", lambda: s.focused("Queued file change"))
    s.button(decision)


def exercise(opts):
    with StorageFixture(file_actions=True, preview_source="= A shared paper\n") as fixture:
        project = fixture.files
        with workspace("queue.txt", "Local\n", opts, profile=PREFS) as s:
            root = s.path.parent / "work"
            connect(s, fixture, root)
            path = root / ".tiptoptyp/overleaf-session.json"
            s.post("open", str(root / "preview.typ"))
            s.trigger("tabs.use_for_preview")
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            menu(s, "", "folder")
            name_item(s, "New folder", "notes")
            sync(s)
            menu(s, "", "new")
            name_item(s, "New document", "sample.txt")
            sync(s)
            owner = s.post("state")["owner"]
            original = project.entry("sample.txt")["id"]
            offline(s)
            n = len(project.operations)
            menu(s, "sample.txt", "rename")
            name_item(s, "Rename", "paper.txt")
            pending(s, 1)
            assert (root / "sample.txt").is_file() and not (root / "paper.txt").exists()
            menu(s, "sample.txt", "rename")
            name_item(s, "Rename", "second.txt")
            pending(s, 1)
            assert "already" in state(s)["message"]
            assert len(project.operations) == n
            assert not reconnect(s)["file_changes"]
            assert (root / "paper.txt").exists() and project.entry("paper.txt")["id"] == original
            assert s.post("state")["owner"] == owner and s.focused("paper.txt")
            offline(s)
            menu(s, "paper.txt", "move")
            name_item(s, "Choose folder", root / "notes")
            remove(s, "refs.bib")
            pending(s, 2)
            rows = json.loads(path.read_text())["file_changes"]
            assert [r["action"] for r in rows] == ["move", "delete"]
            assert rows[0]["entry"]["id"] == original
            assert not reconnect(s)["file_changes"]
            assert [r["action"] for r in project.operations[n:]] == ["rename", "move", "delete"]
            assert (root / "notes/paper.txt").exists() and project.entry("notes/paper.txt")["id"] == original
            assert not (root / "refs.bib").exists() and not project.entry("refs.bib")
            assert s.post("state")["owner"] == owner
            offline(s)
            remove(s, "paper.txt")
            pending(s, 1)
            # A separate client changes the file before the next listing.
            with project._lock:
                project._entries[original]["source"] = "Save this.\n"
            changed = reconnect(s)
            assert "changed" in changed["proposal"]["review"], changed
            assert project.source(original) == "Save this.\n"
            review(s, "Cancel")
            assert state(s)["file_changes"] == 1
            review(s, "Forget request")
            assert "untouched" in s.post("wait", "overleaf", 18000)["overleaf"]["message"]
            assert state(s)["file_changes"] == 0 and project.source(original) == "Save this.\n"
            wait_for("fresh text", lambda: s.source() == "Save this.\n")
            offline(s)
            remove(s, "paper.txt")
            pending(s, 1)
            s.post("open", str(s.path.parent))
            wait_for("departed", lambda: not state(s)["url"])
            s.post("open", str(root))
            wait_for("reopened", lambda: state(s)["name"] == changed["name"])
            pending(s, 1)
            restored = reconnect(s)
            assert "previous session" in restored["proposal"]["review"], restored
            assert project.source(original) == "Save this.\n" and (root / "notes/paper.txt").is_file()
            if opts.capture:
                s.snapshot("Restored file request")
            review(s, "Delete from Overleaf")
            sync(s)
            assert state(s)["file_changes"] == 0 and not project.entry("notes/paper.txt")
            assert json.loads(path.read_text())["file_changes"] == []
            assert next((root / ".tiptoptyp/overleaf-sync/removed").rglob("paper.txt")).read_text() == "Save this.\n"
            offline(s)
            assert not reconnect(s)["file_changes"] and fixture.source == SOURCE
            assert [r["action"] for r in project.operations[n:]] == ["rename", "move", "delete", "delete"]
            assert [t["name"] for t in s.post("state")["chrome"]["tabs"] if t["pinned"]] == ["preview.typ"]
            print("PASS offline rename, move and delete, duplicate refusal, remote edits, forget, restart, approval and no replay")


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
