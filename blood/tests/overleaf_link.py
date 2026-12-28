"""Two-way link tests. Browser requests go only to the local Overleaf fixture."""
import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile

from document import configure, wait_for
from overleaf_sync import ASSET_BYTES, SOURCE, StorageFixture, Sync

PAPER = "= Original\n"
LOCAL = "Local working version.\n"
NOTE = "Only local, with β\n"


def setup(directory):
    folder = Path(directory).resolve() / "project"
    folder.mkdir()
    (folder / "main.txt").write_text(LOCAL)
    (folder / "journey.txt").write_text(NOTE)
    (folder / "ignored.dat").write_text("ignored file")
    (folder / ".gitignore").write_text("ignored.dat\n")
    (folder / "keys.pem").write_text("placeholder")
    (folder / "preview.typ").write_text(PAPER)
    (folder / "preview.pdf").write_text("generated")
    (folder / "alias").symlink_to(folder / "main.txt")
    return folder


def compare(tmp, opts, folder, fixture, name):
    scratch = Path(tmp).resolve() / name
    scratch.mkdir()
    return Sync(opts, scratch, fixture.url, online=True, destination=folder)


def review(worker):
    sheet = worker.wait(None, event="link.review")["sheet"]
    assert sheet["ticket"] > 0
    return sheet


def decide(worker, sheet, decision):
    answers = [decision if x["choice"] == "decide" else x["choice"] for x in sheet["rows"]]
    worker.send(command="link.accept", ticket=sheet["ticket"], answers=answers)


def stale(opts):
    with tempfile.TemporaryDirectory() as tmp, StorageFixture(file_actions=True, preview_source=PAPER) as fixture:
        fixture.release_assets.set()
        folder = setup(tmp)
        with compare(tmp, opts, folder, fixture, "stale") as worker:
            sheet = review(worker)
            assert sheet["matched"] == 1 and sheet["rows"][0]["path"] == "main.txt", sheet
            assert {r["path"]: r["choice"] for r in sheet["rows"]} == {
                "main.txt": "decide", "journey.txt": "upload", "fixture.bin": "download", "refs.bib": "download"}, sheet
            worker.send(command="link.preview", ticket=sheet["ticket"], index=0)
            text = worker.wait(None, event="link.preview")
            assert text["local"] == LOCAL and text["remote"] == SOURCE, text
            (folder / "preview.typ").write_text("Changed while reviewing")
            decide(worker, sheet, "local")
            failure = worker.wait(None, event="failure")
            assert "changed" in failure["message"].lower(), failure
        assert not (folder / ".tiptoptyp/overleaf-project.json").exists()
        assert not (folder / "fixture.bin").exists() and (folder / "main.txt").read_text() == LOCAL
        assert fixture.source == SOURCE and not fixture.files.operations and not fixture.files.save_count
    print("PASS private comparison, ignore rules, preview, same-file mutation, no local or remote writes on stale review", flush=True)


def protected(opts):
    with tempfile.TemporaryDirectory() as tmp, StorageFixture(file_actions=True, preview_source=PAPER) as fixture:
        fixture.release_assets.set()
        folder = setup(tmp)
        collision = folder / "main-local.txt"
        collision.write_text("Do not replace me")
        with compare(tmp, opts, folder, fixture, "collision") as worker:
            sheet = review(worker)
            decide(worker, {**sheet, "ticket": sheet["ticket"] + 1}, "remote")
            decide(worker, sheet, "both")
            assert "main-local.txt" in worker.wait(None, event="failure")["message"]
        assert collision.read_text() == "Do not replace me" and (folder / "main.txt").read_text() == LOCAL
        with compare(tmp, opts, folder, fixture, "competing") as worker:
            sheet = review(worker)
            with Sync(opts, folder, fixture.url) as other:
                other.wait("Offline")
                marker = folder / ".tiptoptyp/overleaf-project.json"
                prior = marker.read_bytes()
                decide(worker, sheet, "local")
                assert "session" in worker.wait(None, event="failure")["message"]
                assert marker.read_bytes() == prior and (folder / "main.txt").read_text() == LOCAL
        assert not (folder / "fixture.bin").exists() and not fixture.files.operations and not fixture.files.save_count
        assert not list((folder / ".tiptoptyp").glob("link-*"))
    print("PASS stale ticket, Keep both name collision, competing lease, other project preserved", flush=True)


def install(opts, choice):
    with tempfile.TemporaryDirectory() as tmp, StorageFixture(file_actions=True, preview_source=PAPER) as fixture:
        fixture.release_assets.set()
        folder = setup(tmp)
        (folder / "notes").mkdir()
        (folder / "notes/idea.txt").write_text("A new idea.\n")
        (folder / "fig.bin").write_bytes(b"\x00\x81\x02")
        subprocess.run(["git", "init", "-q", str(folder)], check=True)
        with compare(tmp, opts, folder, fixture, "staged") as worker:
            sheet = review(worker)
            decide(worker, sheet, choice)
            assert worker.wait(None, event="link.accepted")["ticket"] == sheet["ticket"]
            decide(worker, sheet, "remote" if choice == "local" else "local")
            state = worker.wait("Connected", queued=0)
            assert state["additions"]
            assert not state["conflicts"] and not state["message"], state
            assert (folder / "fixture.bin").read_bytes() == ASSET_BYTES
            assert (folder / "main.txt").read_text() == (LOCAL if choice == "local" else SOURCE)
            assert fixture.source == (folder / "main.txt").read_text()
            assert fixture.files.entry("journey.txt")["source"] == NOTE
            assert fixture.files.entry("notes/idea.txt")["source"] == "A new idea.\n"
            assert fixture.files.entry("fig.bin")["bytes"] == b"\x00\x81\x02"
            for excluded in ["keys.pem", "ignored.dat", "preview.pdf", "alias"]:
                assert not fixture.files.entry(excluded)
            if choice == "both":
                assert (folder / "main-local.txt").read_text() == fixture.files.entry("main-local.txt")["source"] == LOCAL
            if choice == "remote":
                backup, = (folder / ".tiptoptyp").glob("before-link-*/main.txt")
                assert backup.read_text() == LOCAL
            assert (folder / ".tiptoptyp/overleaf-project.json").is_file()
            assert not list((folder / ".tiptoptyp").glob("link-*"))
            before = (len(fixture.files.operations), fixture.files.save_count)
        grant = state["additions"]
        if choice == "both":
            clone = Path(tmp) / "copied"
            shutil.copytree(folder, clone, symlinks=True)
            (clone / "private.txt").write_text("This folder was never linked by the user")
            with Sync(opts, clone, fixture.url, online=True, additions=grant) as copied:
                copied.wait("Connected", message="Cannot monitor")
                assert not fixture.files.entry("private.txt")
        with Sync(opts, folder, fixture.url, online=True, additions=grant) as resumed:
            state = resumed.wait("Connected", queued=0)
            assert not state["conflicts"] and before == (len(fixture.files.operations), fixture.files.save_count)
    print("PASS approved", choice, "text, nested folder, attachment, local backups, reopen without duplicate publication", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--only", choices=["stale", "protected", "local", "remote", "both"])
    options = configure(parser)
    if options.only in (None, "stale"):
        stale(options)
    if options.only in (None, "protected"):
        protected(options)
    for mode in ["local", "remote", "both"]:
        if options.only in (None, mode):
            install(options, mode)
