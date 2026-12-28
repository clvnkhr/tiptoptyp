"""Explicit imports for a persistent mirror, using a local browser fixture."""
import argparse
from document import configure, wait_for, workspace
from explorer import target
from overleaf import PREFS, StorageFixture, connect, form, phase, state
from overleaf_files import sync
from palette import act


def drop(s, paths, folder=""):
    wait_for("visible destination", lambda: target(s, folder))
    row = target(s, folder)
    assert s.post("drop-files", row["x"], row["y"], *map(str, paths))["accepted"]
    wait_for("drop completion", lambda: s.post("imports")["importing"] == 0, 15)


def exercise(opts):
    with StorageFixture(file_actions=True, preview_source="= Paper\n") as fixture:
        with workspace("Drop.txt", "Local project\n", opts, profile=PREFS) as s:
            root = s.path.parent / "working"
            connect(s, fixture, root)
            project = fixture.files
            src = s.path.parent / "illustrations"
            src.mkdir()
            (src / "notes.tex").write_text("A caption.\n")
            (src / "sub").mkdir()
            (src / "sub/figure.bin").write_bytes(b"\0\1\2\3")
            (src / "notes.pdf").write_text("output next to source")
            (src / "notes.aux").write_text("generated")
            (src / ".env").write_text("no")
            (src / "secret.pem").write_text("no")
            (src / "ignored.dat").write_text("no")
            (src / ".gitignore").write_text("*.dat\n")
            (src / "link").symlink_to(src / "notes.tex")
            outside = root / "unrelated.txt"
            outside.write_text("No consent for other items.\n")
            extra = s.path.parent / "more.bib"
            extra.write_text("@book{book, title={Dropped}}\n")
            drop(s, [src, extra, src / ".env", src / "link"])
            folder = root / src.name
            assert folder.is_dir(), s.post("state")["chrome"]["status"]
            assert {str(p.relative_to(folder)) for p in folder.rglob("*")} == {"notes.tex", "sub", "sub/figure.bin"}
            assert not (root / ".env").exists() and not (root / "link").exists()
            assert not list(root.glob(".tiptoptyp-*"))
            def populated():
                view = state(s)
                if view.get("message") and view.get("phase") == "Offline":
                    raise AssertionError(view)
                return (project.entry("illustrations/sub/figure.bin") or {}).get("bytes") == b"\0\1\2\3"

            try:
                wait_for("nested upload", populated, 30)
            except AssertionError:
                print("Last file action", state(s), project.operations, s.post("state")["chrome"]["status"], flush=True)
                raise
            wait_for("text upload", lambda: (project.entry(extra.name) or {}).get("source") == extra.read_text(), 25)
            sync(s)
            assert project.entry("illustrations/notes.tex")["source"] == "A caption.\n"
            assert not project.entry("unrelated.txt") and not project.entry("illustrations/ignored.dat")
            s.post("open", str(root / "preview.typ"))
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            if opts.capture:
                s.snapshot("imported")
            writes = len(project.operations), project.save_count
            drop(s, [src, extra])
            sync(s)
            assert (len(project.operations), project.save_count) == writes
            from save_io import hold
            race = s.path.parent / "unsettled"
            race.mkdir()
            (race / "proof.txt").write_text("First revision.")
            with hold(race, writing=True):
                row = target(s, "")
                assert s.post("drop-files", row["x"], row["y"], str(race))["accepted"]
                wait_for("approved directory", lambda: s.post("imports")["phase"] == "copying")
                (race / "proof.txt").write_text("Different content.")
                (race / "late.txt").write_text("New file.")
            wait_for("rejected tree", lambda: s.post("imports")["phase"] == "idle")
            assert not (root / race.name).exists() and not list(root.glob(".tiptoptyp-*"))
            assert not project.entry(race.name)
            print("PASS changed source rejected between inspection and copy with no partial tree", flush=True)
            print("PASS explicit file and folder drops, generated and ignored files, links, isolated scope, binary and text, no duplicates", flush=True)
            act(s, "workspace.overleaf_disconnect")
            phase(s, "Offline")
            pending = s.path.parent / "later.txt"
            pending.write_text("After reconnect.\n")
            changed = s.path.parent / "changed.txt"
            changed.write_text("Reviewed content.\n")
            drop(s, [changed, pending], src.name)
            assert (folder / pending.name).read_text() == pending.read_text()
            assert not project.entry("illustrations/later.txt")
            (folder / changed.name).write_text("New bytes were never approved.\n")
            wait_for("persisted drop", lambda: any("later.txt" in p.read_text() for p in
                     (s.path.parent / "prefs").glob(".overleaf-import-*.json")))
            s.post("open", str(s.path.parent))
            wait_for("left sync worker", lambda: not state(s)["url"])
            s.post("open", str(root))
            wait_for("restored identity", lambda: state(s).get("name") and state(s)["phase"] == "Offline")
            act(s, "workspace.overleaf_reconnect")
            wait_for("explicit offline file", lambda: (project.entry("illustrations/later.txt") or {}).get("source") == pending.read_text(), 30)
            sync(s)
            assert not project.entry("unrelated.txt") and not project.entry("illustrations/changed.txt")
            writes = len(project.operations), project.save_count
            act(s, "workspace.overleaf_disconnect")
            phase(s, "Offline")
            withdrawn = s.path.parent / "unpublished.txt"
            withdrawn.write_text("Keep this copy local.\n")
            drop(s, [withdrawn])
            wait_for("one pending import", lambda: state(s)["pending_drops"] == 1)
            form(s)
            if opts.capture:
                s.snapshot("offline")
            s.button("Keep imports local")
            wait_for("withdrawn imports", lambda: state(s)["pending_drops"] == 0)
            act(s, "workspace.overleaf_reconnect")
            wait_for("begin reconnect", lambda: state(s)["phase"] != "Offline")
            phase(s, "Connected")
            sync(s)
            assert (root / withdrawn.name).read_text() == withdrawn.read_text()
            assert not project.entry(withdrawn.name)
            assert (len(project.operations), project.save_count) == writes
            s.post("open", str(root / "preview.typ"))
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            print("PASS disconnected folder drop, restored worker, changed-file rejection, withdrawal, no replay on a second reconnect", flush=True)


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
