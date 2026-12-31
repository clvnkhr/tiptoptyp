"""Exercise the first-link review without desktop input or a remote account."""
import argparse
from pathlib import Path

from document import configure, wait_for, workspace
from overleaf import PREFS, form, state, write, phase
from overleaf_auth import Login
from overleaf_files import sync
from overleaf_link import LOCAL, NOTE, PAPER, SOURCE, setup
from palette import act
from explorer import target
from settings_search import prefs


def review(s, fixture, folder, reconnect=False):
    if reconnect:
        form(s)
        write(s, "directory", folder)
    else:
        act(s, "Sync workspace with Overleaf", "workspace.overleaf_link")
        assert Path(state(s)["directory"]).resolve() == folder
    write(s, "url", fixture.url)
    s.button("Connect")
    assert s.focused("Compare with Overleaf"), state(s)
    if reconnect:
        wait_for("sign-in prompt", lambda: "Sign in" in state(s).get("message", ""), 18)
        assert fixture.auth_observation()["login_requests"] == 1
        fixture.submit.set()

    def ready():
        view = state(s)
        if view["phase"] == "failed":
            raise AssertionError(view)
        return view["phase"] == "review" and (not view["answers"] or view["preview"])

    wait_for("first link review", ready, 25)
    assert not (folder / ".tiptoptyp/overleaf-project.json").exists()
    return state(s)


def linked(s):
    def finished():
        if not s.focused("Compare with Overleaf"):
            return True
        result = state(s)
        if result["phase"] == "failed":
            raise AssertionError(result)
        return False

    wait_for("review installed", finished, 20)
    sync(s)


def exercise(opts):
    with Login(file_actions=True, preview_source=PAPER) as fixture:
        fixture.release_assets.set()
        with workspace("start-link.txt", "One project", opts, profile=PREFS) as s:
            folder = setup(s.path.parent)
            marker = folder / ".tiptoptyp/overleaf-project.json"
            main = folder / "main.txt"
            s.post("open", str(folder))
            s.post("open", str(main))
            assert s.source() == main.read_text()
            before = review(s, fixture, folder)
            assert not before["ready"] and "overleaf.link.accept" not in s.controls()
            if opts.capture:
                s.snapshot("link-review")
            s.key("enter")
            assert state(s) == before
            s.key("down")
            assert state(s)["index"] == 1
            s.button("main.txt")
            wait_for("matching text preview", lambda: state(s)["index"] == 0 and state(s)["preview"])
            s.button("overleaf.link.both")
            assert state(s)["ready"] and state(s)["answers"][0] == "both"
            s.post("resize", 518, 414)
            if opts.capture:
                s.snapshot("link-compact")
            s.key("escape")
            assert not marker.exists() and main.read_text() == LOCAL and not (folder / "fixture.bin").exists()
            assert fixture.source == SOURCE and not fixture.files.operations and not fixture.files.save_count
            print("PASS first link cancel, keyboard, file selection, compact choices, zero writes", flush=True)

            review(s, fixture, folder)
            s.button("overleaf.link.local")
            if opts.capture:
                s.snapshot("link-approved")
            s.button("overleaf.link.accept")
            linked(s)
            assert marker.exists() and fixture.source == main.read_text() == LOCAL and s.source() == LOCAL
            assert fixture.files.entry("journey.txt")["source"] == NOTE and (folder / "fixture.bin").exists()
            before = (len(fixture.files.operations), fixture.files.save_count)
            act(s, "workspace.overleaf_forget")
            s.button("Forget sync")
            wait_for("detach", lambda: not marker.exists() and not state(s)["url"])
            fixture.enable_auth()
            again = review(s, fixture, folder, reconnect=True)
            assert again["ready"] and not again["answers"], again
            if opts.capture:
                s.snapshot("link-matching")
            s.key("enter")
            linked(s)
            assert marker.exists() and before == (len(fixture.files.operations), fixture.files.save_count)
            print("PASS live handoff, upload, download, detach, relink unchanged without duplicate writes", flush=True)
            grant = prefs(s)["overleaf_storage"][fixture.url]["sync_new_files"]
            assert grant and state(s)["additions"] == grant
            finder = folder / "finder.bib"
            finder.write_text("Incomplete\n")
            finder.write_text("@book{finder, title={Added from Finder}}\n")
            wait_for("Finder addition", lambda: (fixture.files.entry(finder.name) or {}).get("source") == finder.read_text(), 22)
            sync(s)
            wait_for("Explorer shows Finder addition", lambda: target(s, finder.name))
            assert fixture.files.save_count == before[1] + 1
            assert fixture.files.entry("keys.pem") is None and not fixture.files.entry("ignored.dat")
            assert not fixture.files.entry("preview.pdf") and not fixture.files.entry("alias")
            subfolder = folder / "new files"
            subfolder.mkdir()
            binary = subfolder / "notes.bin"
            binary.write_bytes(b"\x80\x00data")
            wait_for("new nested attachment", lambda: (fixture.files.entry("new files/notes.bin") or {}).get("bytes") == binary.read_bytes(), 24)
            sync(s)
            assert s.source() == LOCAL
            print("PASS Explorer discovery, partial write coalescing, ignored files, new folder and binary attachment", flush=True)
            act(s, "workspace.overleaf_disconnect")
            phase(s, "Offline")
            waiting = folder / "new files/while offline.txt"
            waiting.write_text("Wait for the authenticated session.\n")
            assert not fixture.files.entry("new files/while offline.txt")
            act(s, "workspace.overleaf_reconnect")
            phase(s, "Connected", 0)
            wait_for("resume observed folder", lambda: (fixture.files.entry("new files/while offline.txt") or {}).get("source") == waiting.read_text(), 22)
            sync(s)
            s.post("open", str(folder / "preview.typ"))
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            print("PASS sign-in during comparison, offline arrival and resumed delivery to the same project", flush=True)


def expired(opts):
    with Login(file_actions=True, preview_source=PAPER) as fixture:
        fixture.release_assets.set()
        with workspace("stale-link.txt", "Outside", opts, profile=PREFS, extra=("--ui-theme", "forest-dark")) as s:
            folder = setup(s.path.parent)
            for i in range(16):
                (folder / f"note {i:02}.txt").write_text(f"{i}.\n")
            main = folder / "main.txt"
            main.write_text(LOCAL + "".join(f"Line {i} with π.\n" for i in range(80)))
            s.post("open", str(folder))
            s.post("open", str(main))
            assert s.source() == main.read_text()
            review(s, fixture, folder)
            initial = state(s)
            s.post("wheel", 0, .25, 100, 200)
            assert state(s)["first"] == 0
            s.post("wheel", 0, 48.75, 100, 200)
            assert state(s)["first"] == 1
            s.post("wheel", 0, -.25, 100, 200)
            assert state(s)["first"] == 1 and state(s)["index"] == initial["index"]
            s.post("wheel", 0, 220, 100, 200)
            assert state(s)["first"] > 0 and state(s)["offset"] == 0
            s.post("wheel", 0, -800, 100, 200)
            s.post("wheel", 0, .25, 400, 200)
            partial = state(s)
            assert partial["offset"] == 0 and abs(partial["top"] - .25) < .01, partial
            assert partial["index"] == initial["index"] and partial["answers"] == initial["answers"]
            s.post("wheel", 0, 180, 400, 200)
            assert state(s)["first"] == 0 and state(s)["offset"] > 0
            s.button("overleaf.link.remote")
            if opts.capture:
                s.snapshot("link-scrolled")
            changed = folder / "preview.typ"
            changed.write_text("Updated while comparing.\n")
            s.button("overleaf.link.accept")
            wait_for("expired comparison", lambda: state(s)["phase"] == "failed")
            assert "changed" in state(s)["message"]
            if opts.capture:
                s.snapshot("link-stale")
            s.button("Close")
            assert not (folder / ".tiptoptyp/overleaf-project.json").exists()
            assert fixture.source == SOURCE and not fixture.files.operations and not fixture.files.save_count
            assert main.read_text().startswith(LOCAL) and s.source() == main.read_text()
            changed.write_text(PAPER)
            for path in folder.glob("note *.txt"):
                path.unlink()
            review(s, fixture, folder)
            s.button("overleaf.link.remote")
            s.button("overleaf.link.accept")
            linked(s)
            assert main.read_text() == s.source() == SOURCE
            backup, = (folder / ".tiptoptyp").glob("before-link-*/main.txt")
            assert backup.read_text().startswith(LOCAL)
            print("PASS independent file and diff scrolling, stale review, retry, local backup and safe active tab reload", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    exercise(options)
    expired(options)
