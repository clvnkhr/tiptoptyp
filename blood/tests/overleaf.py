"""Drive real hidden Blood UI windows and a loopback-only browser."""
import argparse
import json

from document import configure, workspace, wait_for
from overleaf_sync import StorageFixture, SOURCE, DOCUMENT, ASSET_BYTES

PREFS = {"tex": {"formatter": "disabled"}, "ltex": {"enabled": False}}


def form(s):
    s.trigger("file.overleaf")
    wait_for("Overleaf dialog", lambda: s.focused("Overleaf"))


def write(s, name, text):
    s.post("focus", "overleaf." + name)
    s.key("cmd+a")
    s.post("text", str(text))


def state(s):
    return s.post("overleaf")["overleaf"]


def phase(s, target, pending=None):
    last = None

    def check():
        nonlocal last
        last = state(s)
        if "phase" not in last:
            raise AssertionError(last)
        if last["phase"] == "Offline" and target != "Offline" and last["message"] and "Local changes" not in last["message"]:
            raise AssertionError(last)
        return last["phase"] == target and (pending is None or last["queued"] == pending)

    try:
        wait_for(target, check, 30)
    except AssertionError:
        print("Last Overleaf state", last, flush=True)
        raise
    return last


def connect(s, fixture, root, capture=False):
    form(s)
    write(s, "url", "https://www.overleaf.com/project/" + "a"*24)
    s.button("Connect")
    assert "localhost" in state(s)["note"]
    write(s, "url", fixture.url)
    write(s, "directory", root)
    if capture:
        s.snapshot("Overleaf connection")
    s.button("Connect")
    result = s.post("wait", "overleaf", 30000)["overleaf"]
    assert result["phase"] == "Connected", result
    wait_for("Root document", lambda: s.focused("main.txt"))
    assert s.source() == SOURCE and (root / "main.txt").read_text() == SOURCE
    assert (root / "fixture.bin").read_bytes() == ASSET_BYTES
    assert result["files"] >= 2 and result["remaining"] == 0


def edit(s, text):
    s.replace(text)
    s.key("cmd+s")


def exercise(opts):
    with StorageFixture(presence=True, preview_source="= Collaboration\nHello world.\n") as fixture:
        fixture.release_assets.set()
        with workspace("local.txt", "Opening a remote project", opts, profile=PREFS) as s:
            root = s.path.parent / "remote copy"
            connect(s, fixture, root, opts.capture)
            assert fixture.presence_requested.wait(5)
            fixture.move_peer(DOCUMENT, 0, 3)
            wait_for("participant", lambda: "Fixture Collaborator" in s.post("overleaf")["peers"])
            if opts.capture:
                s.snapshot("Connected workspace")
            saved = "A revision ✨\n"
            edit(s, saved)
            assert s.post("wait", "overleaf", 30000)["overleaf"]["queued"] == 0
            assert fixture.source == saved
            phase(s, "Connected", 0)
            fixture.remove_peer()
            wait_for("participant departure", lambda: s.post("overleaf")["peers"] == [])
            s.post("open", str(root / "preview.typ"))
            wait_for("local project preview", lambda: s.focused("preview.typ"))
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.trigger("tabs.use_for_preview")
            s.post("open", str(root / "main.txt"))
            form(s)
            s.button("Disconnect")
            phase(s, "Offline")
            mine = "Mine\n"
            edit(s, mine)
            phase(s, "Offline", 1)
            assert fixture.source == saved and (root / "main.txt").read_text() == mine
            fixture.replace_remote("Theirs\n")
            form(s)
            s.button("Reconnect")
            assert phase(s, "Connected", 0)["conflicts"] == ["main.txt"]
            assert s.source() == mine and fixture.source == "Theirs\n"
            for cancel in [True, False]:
                form(s)
                s.button("Review changes…")
                wait_for("side by side conflict", lambda: s.focused("Review changes"))
                if cancel:
                    if opts.capture:
                        s.snapshot("Overleaf review")
                    s.key("escape")
                    assert state(s)["conflicts"] == ["main.txt"]
                else:
                    s.button("Choose version")
                    s.button("Keep local")
                    assert s.source() == mine and fixture.source == "Theirs\n"
                    s.key("cmd+s")
            wait_for("reviewed edit", lambda: fixture.source == mine)
            assert phase(s, "Connected", 0)["conflicts"] == []
            assert fixture.save_count == 2
            for mode in ["Use Overleaf", "Edit merge"]:
                form(s)
                s.button("Disconnect")
                phase(s, "Offline")
                edit(s, "local " + mode + "\n")
                phase(s, "Offline", 1)
                remote = "cloud " + mode + "\n"
                fixture.replace_remote(remote)
                form(s)
                s.button("Reconnect")
                assert phase(s, "Connected", 0)["conflicts"] == ["main.txt"]
                form(s)
                s.button("Review changes…")
                wait_for("review", lambda: s.focused("Review changes"))
                s.button("Choose version")
                s.button(mode)
                if mode == "Edit merge":
                    s.key("cmd+a")
                    mine = "resolved together\n"
                    s.post("text", mine)
                    s.button("Apply")
                else:
                    mine = remote
                assert s.source() == mine and fixture.source == remote
                assert (root / "main.txt").read_text() != mine
                s.key("cmd+s")
                wait_for("resolution saved", lambda: not state(s)["conflicts"] and fixture.source == mine)
                phase(s, "Connected", 0)
            assert fixture.save_count == 3
            session = json.loads((root / ".tiptoptyp/overleaf-session.json").read_text())
            assert session["has_page_state"] and session["active_document"] == DOCUMENT
            assert len(session["open_documents"]) == 2 and session["preview_document"] == "f" * 24, session
            form(s)
            s.button("Disconnect")
            phase(s, "Offline")
            s.post("open", str(s.path.parent))
            wait_for("local workspace", lambda: not state(s)["url"])
            s.post("open", str(root))
            wait_for("offline rejoin", lambda: state(s)["name"] == fixture.project_name)
            phase(s, "Offline")
            wait_for("all restored tabs", lambda: len(s.post("state")["chrome"]["tabs"]) == 2, 4)
            assert s.source() == mine
            assert [tab["name"] for tab in s.post("state")["chrome"]["tabs"] if tab["pinned"]] == ["preview.typ"]
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            print("PASS connection, downloads, collaborator, acknowledged save, local preview, offline edit, conflict cancel, review and reopen", flush=True)


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
