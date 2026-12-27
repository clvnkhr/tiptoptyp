"""Exercise the unmodified hosted editor bridge on a private localhost fixture."""
import base64
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from overleaf_storage_fixture import StorageFixture, DOCUMENT, SOURCE, ASSET_BYTES


class Session:
    def __init__(self, folder, url):
        self.child = subprocess.Popen(["node", ROOT / "blood/services/overleaf.mjs", "--isolated"],
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        self.pending = b""
        self.generation = 0
        self.send("connect", url=url, data=folder, profile="8c" * 16)

    def send(self, command, **values):
        payload = json.dumps(dict(command=command, epoch=7, generation=self.generation) | values).encode()
        self.child.stdin.write(f"Content-Length: {len(payload)}\r\n\r\n".encode() + payload)

    def read(self, deadline):
        while True:
            header, end, body = self.pending.partition(b"\r\n\r\n")
            if end:
                n = int(header.split(b": ")[1])
                if len(body) >= n:
                    self.pending = body[n:]
                    data = json.loads(body[:n])
                    assert data["epoch"] == 7
                    self.generation = data["generation"]
                    return data
            assert select.select([self.child.stdout], [], [], max(0, deadline-time.monotonic()))[0], "Timeout"
            incoming = os.read(self.child.stdout.fileno(), 65536)
            assert incoming, self.child.poll()
            self.pending += incoming

    def until(self, *names):
        deadline = time.monotonic() + 30
        events = {}
        while set(names) - events.keys():
            data = self.read(deadline)
            kind = data["event"]
            if kind in ("failure", "error", "conflict") and kind not in names:
                raise AssertionError(data.get("message"))
            if data.get("state") == "error":
                raise AssertionError(data.get("message"))
            events[kind] = data
        return events

    def close(self):
        self.child.stdin.close()
        self.child.wait(timeout=8)


def check():
    with tempfile.TemporaryDirectory() as folder:
        denied = Session(folder, "https://www.overleaf.com/project/" + "a"*24)
        try:
            assert "address" in denied.until("failure")["failure"]["message"]
        finally:
            denied.close()
        assert not any(Path(folder).iterdir())
        with StorageFixture(connection_events=True) as fixture:
            fixture.release_assets.set()
            s = Session(folder, fixture.url)
            try:
                events = s.until("project", "file", "document")
                assert events["document"]["source"] == SOURCE
                assert events["project"]["root_doc"] == DOCUMENT
                assert base64.b64decode(events["file"]["base64"]) == ASSET_BYTES
                assert fixture.connection_requested.wait(3)
                old = s.generation
                fixture.depart_page()
                assert s.until("navigation")["navigation"]["state"] == "away"
                fixture.restore_page()
                s.send("reconnect")
                s.until("project", "document", "file")
                assert s.generation > old
                s.send("edit", id=DOCUMENT, request=100, source="stale", base=SOURCE, generation=old)
                s.send("edit", id=DOCUMENT, request=101, source="stale", base=SOURCE, epoch=6)
                saved = "2026 — 新 🎇\n"
                s.send("edit", id=DOCUMENT, request=102, source=saved, base=SOURCE)
                ack = s.until("ack")["ack"]
                assert ack["source"] == saved and ack["request"] == 102
                assert fixture.source == saved and fixture.save_count == 1
                s.send("edit", id=DOCUMENT, request=103, source="old", base=SOURCE)
                assert s.until("conflict")["conflict"]["source"] == saved
                assert fixture.save_count == 1
                s.send("disconnect")
            finally:
                s.close()
            assert s.child.returncode == 0
        print("PASS loopback-only isolation, downloads, departure, reload, stale generations, confirmed edit and conflict")


if __name__ == "__main__":
    check()
