"""A sync link can be withdrawn without deleting either working copy."""
import argparse
import json
from pathlib import Path
import tempfile

from document import configure, wait_for, workspace
from overleaf import PREFS, connect, phase, state
from overleaf_sync import StorageFixture, Sync, SOURCE
from palette import act, denied
from settings_search import prefs


def worker(opts):
    url = "http://127.0.0.1:443/project/" + "a" * 24
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        records = root / ".tiptoptyp"
        marker = records / "overleaf-project.json"
        outside = root / "keep.txt"
        outside.write_text("unchanged")
        with Sync(opts, root, url) as client:
            status = client.wait("Offline")
            args = {k: status[k] for k in ("tree", "url", "epoch", "generation")}
            before = marker.read_bytes()

            def detach(ticket, **updates):
                client.send(command="detach", request={**args, **updates, "ticket": ticket})
                reply = client.wait(None, event="detached")
                assert reply["ticket"] == ticket
                return reply["error"]

            assert detach(12, generation=status["generation"] + 1) and marker.read_bytes() == before
            marker.write_text(json.dumps({**json.loads(before), "persistent": False}))
            assert detach(13) and not list(records.glob("detached-*"))
            marker.write_bytes(before)
            extra = records / "overleaf-files.json"
            extra.symlink_to(outside)
            assert detach(14) and marker.read_bytes() == before and outside.read_text() == "unchanged"
            extra.unlink()
            extra.write_text("old data")
            assert not detach(15)
            archive, = records.glob("detached-*")
            assert not marker.exists() and (archive / marker.name).read_bytes() == before
            assert not extra.exists() and (archive / extra.name).read_text() == "old data"
            assert outside.read_text() == "unchanged"
        print("PASS stale generation, changed project, link refusal, private archive and local files preserved", flush=True)


def link(opts):
    with StorageFixture(preview_source="= Project\n") as fixture:
        fixture.release_assets.set()
        with workspace("start.txt", "Local", opts, profile=PREFS) as s:
            root = s.path.parent / "project"
            records = root / ".tiptoptyp"
            marker = records / "overleaf-project.json"
            connect(s, fixture, root)
            act(s, "workspace.overleaf_refresh")
            result = s.post("wait", "overleaf", 30000)["overleaf"]
            assert result["phase"] == "Connected"
            denied(s, "workspace.overleaf_reconnect")
            act(s, "workspace.overleaf_disconnect")
            phase(s, "Offline")
            denied(s, "workspace.overleaf_refresh")
            act(s, "workspace.overleaf_reconnect")
            phase(s, "Connected")
            s.replace("Unsaved edit")
            denied(s, "workspace.overleaf_forget")
            s.replace(SOURCE)
            act(s, "workspace.overleaf_forget")
            s.button("Cancel")
            assert marker.exists() and state(s)["phase"] == "Connected"
            act(s, "workspace.overleaf_forget")
            s.button("Forget sync")
            wait_for("local working copy", lambda: not state(s)["url"])
            archive, = records.glob("detached-*")
            assert (archive / "overleaf-sync/tree.json").is_file() and not marker.exists()
            assert (root / "main.txt").read_text() == SOURCE == s.source()
            assert any(Path(p).resolve() == root for p in prefs(s)["detached_overleaf_copies"])
            assert not fixture.save_count
            denied(s, "workspace.overleaf_reconnect")
            s.post("open", str(s.path.parent))
            s.post("open", str(root))
            wait_for("local project", lambda: Path(s.post("state")["chrome"]["root"]).resolve() == root)
            assert not state(s)["url"] and not marker.exists()
            print("PASS refresh, offline, reconnect, unsaved refusal, cancel, forget, reopen local and no remote writes", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    worker(options)
    link(options)
