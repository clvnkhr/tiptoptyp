"""Exercise cancellation and delayed replies with the test-only HTTP transport."""
import argparse
import json
from pathlib import Path
import tempfile
import subprocess

from document import configure, workspace, wait_for
from menus import point
from packages import SOURCE, CETZ, sample, ready
from window_input import control

URL = "https://packages.typst.org/preview/index.json"


def fetching(s):
    # The editor also owns persistent language servers. Count only its
    # dedicated registry worker and require retirement before the reply.
    p = subprocess.run(["/usr/bin/pgrep", "-P", str(s.app.pid), "-f", "--", "--package-registry"],
                       text=True, capture_output=True, timeout=3)
    assert p.returncode in (0, 1), p.stderr
    return p.returncode == 0


def run(opts):
    assert b"TTT_CITATION_FIXTURE" in opts.binary.read_bytes(), "Use make fixtures"
    with tempfile.TemporaryDirectory() as folder:
        route = Path(folder) / "routes.json"

        def registry(version, delay):
            rows = [{"name": "cetz", "version": version, "description": "Illustrations"}]
            route.write_text(json.dumps({URL: {"status": 200, "delay": delay, "body": json.dumps(rows)}}))

        registry("8.0.0", True)
        with workspace("PackageOwner.typ", SOURCE, opts, sample(),
                       env={"TTT_CITATION_FIXTURE": str(route)}) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.trigger("view.packages")
            wait_for("local results first", lambda: CETZ in s.post("packages")["packages"])
            s.post("type", "cetz")
            local = s.post("packages")
            assert local["loading"] and local["packages"] == [CETZ], local
            point(s, "packages.versions")
            assert "packages.remove" not in s.controls()
            registry("0.7.0", False)
            s.key("cmd+r")
            assert ready(s, local["epoch"])["query"] == "cetz"
            s.key("enter")
            assert s.post("clipboard")["clipboard"] == '#import "@preview/cetz:0.7.0": *'
            print("PASS local search during fetch, supersession and copy from the accepted request", flush=True)

            registry("9.0.0", True)
            s.key("cmd+r")
            wait_for("refresh started", lambda: s.post("packages")["loading"])
            point(s, "packages.back")
            s.key("cmd+w")
            assert s.focused(s.path.name) and s.source() == SOURCE
            registry("0.9.0", False)
            s.trigger("view.packages")
            state = ready(s)
            assert not state["query"]
            s.post("text", "cetz")
            registry("10.0.0", True)
            s.key("cmd+r")
            wait_for("delayed response", lambda: s.post("packages")["loading"])
            before = control(s, "Copy import @preview/cetz:0.9.0")
            s.post("pointer", "down", before["x"], before["y"])
            ready(s)
            s.post("pointer", "up", before["x"], before["y"])
            assert s.post("clipboard")["clipboard"] == '#import "@preview/cetz:0.7.0": *'
            s.key("enter")
            assert s.post("clipboard")["clipboard"] == '#import "@preview/cetz:10.0.0": *'
            registry("11.0.0", True)
            s.key("cmd+r")
            assert s.post("packages")["loading"]
            wait_for("registry worker", lambda: fetching(s))
            s.key("cmd+w")
            assert s.focused(s.path.name)
            wait_for("worker retirement", lambda: not fetching(s), timeout=1.5)
            assert s.source() == SOURCE and not any(w["title"] == "Settings" for w in s.post("windows")["windows"])
            print("PASS back, close, reopen, stale button release and cancellation on owner departure", flush=True)


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
