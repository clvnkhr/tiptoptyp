"""Run the shipped Blood worker against the repository's local Overleaf frontend."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import subprocess
import tempfile
import time

from overleaf_bridge import ROOT, StorageFixture, SOURCE, DOCUMENT, ASSET_BYTES


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


class Sync:
    def __init__(self, options, root, url="", online=False, *, destination=None, additions=""):
        self.child = subprocess.Popen([options.binary, "--overleaf-worker"], stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE, bufsize=0)
        self.root = root
        self.input = b""
        self.pages = None
        self.send(root=str(root), url=url, data=str(root.parent), isolated=True, online=online,
                  destination=str(destination) if destination else "", additions=additions)

    def send(self, **data):
        packet = json.dumps(data).encode()
        self.child.stdin.write(f"Content-Length: {len(packet)}\r\n\r\n".encode() + packet)

    def read(self, deadline):
        while True:
            header, end, body = self.input.partition(b"\r\n\r\n")
            if end:
                n = int(header.split(b": ")[1])
                if len(body) >= n:
                    self.input = body[n:]
                    return json.loads(body[:n])
            if not select.select([self.child.stdout], [], [], max(0, deadline-time.monotonic()))[0]:
                raise AssertionError("Timeout waiting for worker")
            data = os.read(self.child.stdout.fileno(), 262144)
            assert data, self.child.poll()
            self.input += data

    def wait(self, phase, *, queued=None, timeout=30, message="", event="status"):
        until = time.monotonic()+timeout
        while True:
            value = self.read(until)
            if value["event"] == "pages":
                self.pages = value
            if value["event"] == event and (phase is None or value["phase"] == phase):
                if (queued is None or value["queued"] == queued) and message in value.get("message", ""):
                    return value
            if value["event"] == "failure" or value.get("phase") == "Offline" and value.get("message"):
                raise AssertionError(value["message"])

    def edit(self, text, **kwargs):
        (self.root / "main.txt").write_text(text)
        self.send(command="saved", path="main.txt", hash=digest(text), **kwargs)

    def close(self):
        self.child.stdin.close()
        return self.child.wait(timeout=8)

    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.close()


def local(options):
    with tempfile.TemporaryDirectory(prefix="ttt project ") as tmp:
        base = Path(tmp).resolve()
        root = base / "local copy"
        root.mkdir()
        url = "http://127.0.0.1:443/project/" + "a"*24
        with Sync(options, root, url) as one:
            assert one.wait("Offline")["url"] == url
            with Sync(options, root, url) as two:
                two.wait(None, event="failure", message="other sync")
        with Sync(options, root) as one:
            assert one.wait("Offline")["url"] == url
        with Sync(options, root, url.replace("a"*24, "b"*24)) as wrong:
            wrong.wait(None, event="failure", message="another project")
        outside = base / "elsewhere"
        outside.mkdir()
        for name in ["meta", "lock"]:
            other = base / name
            other.mkdir()
            if name == "meta":
                (other / ".tiptoptyp").symlink_to(outside)
            else:
                (other / ".tiptoptyp").mkdir()
                (other / ".tiptoptyp/overleaf-sync.lock").symlink_to(outside / "lock")
            with Sync(options, other, url) as refused:
                refused.wait(None, event="failure")
            assert not any(outside.iterdir())
        print("PASS exclusive session, descriptor reuse, mismatched projects and symlink refusal", flush=True)


def connected(options):
    with tempfile.TemporaryDirectory(prefix="ttt sync ") as tmp, StorageFixture(connection_events=True) as fixture:
        root = Path(tmp).resolve() / "copy"
        root.mkdir()
        doc = root / "main.txt"
        meta = root / ".tiptoptyp"
        journal = meta / ("overleaf-sync/documents/" + digest(DOCUMENT) + ".json")
        initial = "first\nsecond\nthird\n"
        with Sync(options, root, fixture.url, True) as s:
            s.wait("Downloading")
            assert fixture.asset_requested.wait(5)
            fixture.release_assets.set()
            state = s.wait("Connected")
            assert s.pages["paths"] == ["main.txt"], s.pages
            assert state["files"] == 2 and doc.read_text() == SOURCE
            assert (root / "fixture.bin").read_bytes() == ASSET_BYTES
            assert json.loads(journal.read_text())["document"]["baseline"] == SOURCE
            profile = json.loads((meta / "overleaf-session.json").read_text())["profile_id"]
            assert len(profile) == 16 and any(profile)
            s.edit(initial)
            s.wait("Saving")
            s.wait("Connected", queued=0)
            assert fixture.source == initial and fixture.save_count == 1
            assert fixture.connection_requested.wait(5)
            fixture.lose_connection()
            s.wait("Reconnecting")
            s.wait("Connected")
            assert fixture.project_loads >= 2 and fixture.save_count == 1
            s.send(command="disconnect")
            s.wait("Offline")
            s.edit("first ✨\nsecond\nthird\n")
            s.wait("Offline", queued=1)
            assert fixture.source == initial
        print("PASS private browser hydration, real text and binary checkpoints, save, reconnect and offline edit", flush=True)
        fixture.replace_remote("first\nsecond\nthird ✨\n")
        merged = "first ✨\nsecond\nthird ✨\n"
        with Sync(options, root) as s:
            s.wait("Offline", queued=1)
            assert fixture.save_count == 1
            s.send(command="reconnect")
            s.wait("Saving")
            s.wait("Connected", queued=0)
            assert fixture.source == doc.read_text() == merged
            assert fixture.save_count == 2
            assert json.loads((meta / "overleaf-session.json").read_text())["profile_id"] == profile
            s.send(command="disconnect")
            s.wait("Offline")
            s.edit("mine\nsecond\nthird ✨\n")
            s.wait("Offline", queued=1)
            fixture.replace_remote("theirs\nsecond\nthird ✨\n")
            s.send(command="reconnect")
            state = s.wait("Connected", queued=0)
            assert state["conflicts"] == ["main.txt"], state
            assert doc.read_text().startswith("mine") and fixture.source.startswith("theirs") and fixture.save_count == 2
            record = json.loads(journal.read_text())["document"]
            assert record["conflict"]["base"] == merged and record["baseline"] == fixture.source
        with Sync(options, root) as s:
            assert s.wait("Offline")["conflicts"] == ["main.txt"]
        print("PASS persistent profile, merge after restart, no publication before verification and durable conflicts", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/tiptoptyp-dev")
    parser.add_argument("--local", action="store_true")
    args = parser.parse_args()
    local(args)
    if not args.local:
        connected(args)
