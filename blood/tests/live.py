"""Test real Tinymist paging, selection routing and pinned projects offscreen."""
from pathlib import Path
import argparse
import os
import subprocess
import tempfile

from desktop import ROOT, EVIDENCE, Session, wait_for


def rendered(session, count):
    p = session.post("wait", "preview", 12000)["preview"]
    assert (p["renderer"], p["painted"], p["count"]) == ("Tinymist", True, count), p
    return p["page"]


def trial(binary, viewer):
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    evidence = EVIDENCE / f"live-{viewer}.log"
    with tempfile.TemporaryDirectory() as folder, evidence.open("w") as log:
        root = Path(folder).resolve()
        path = root / "main.typ"
        child = root / "part.typ"
        child.write_text("Chapter")
        path.write_text('#include "part.typ"')
        sentinel = root / "main.png"
        sentinel.write_bytes(b"keep")
        app = subprocess.Popen(
            [binary, "drive", "--" + viewer, "--data-dir", root / "profile", path],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, stderr=log,
            env={**os.environ, "TIPTOPTYP_UI_TRACE": "1"}, start_new_session=True,
        )
        s = Session(app, path)
        try:
            assert rendered(s, 1) == 1
            source = "\n\n#pagebreak()\n\n".join(["= First", "Chapter", "Last page"])
            s.post("key", "cmd+a")
            s.post("text", source)
            assert rendered(s, 3) == 1
            assert path.read_text() != source
            pos = source.index("Last page")
            s.post("select", pos + 1, 0)
            s.post("command", "edit.sync_preview")
            wait_for("forward jump", lambda: s.post("state")["preview"]["page"] == 3)
            assert rendered(s, 3) == 3
            s.post("select", 0, 0)
            box = next(c for c in s.post("controls")["controls"] if c["name"] == "preview")
            scale = (box["width"] - 4) / 595.5
            x = box["x"] - box["width"] / 2 + 2 + 75 * scale
            y = box["y"] - box["height"] / 2 + 78 * scale
            s.post("click", x, y)
            wait_for("reverse jump", lambda: s.post("state")["selection"][0] in range(pos, pos + 3))
            assert s.post("state")["pane"] == "source"
            s.post("command", "preview.popout")
            assert rendered(s, 3) == 3
            s.post("select", 0, 0)
            box = next(c for c in s.post("preview-window", "controls")["controls"] if c["name"] == "preview")
            scale = (box["width"] - 4) / 595.5
            x = box["x"] - box["width"] / 2 + 2 + 75 * scale
            y = box["y"] - box["height"] / 2 + 78 * scale
            s.post("preview-window", "click", x, y)
            wait_for("detached reverse jump", lambda: s.post("state")["selection"][0] in range(pos, pos + 3))
            s.post("preview-window", "close")
            assert rendered(s, 3) == 3
            print("PASS", viewer, "unsaved pages, forward, docked and detached reverse navigation", flush=True)
            s.post("command", "build.toggle_automatic_compilation")
            s.post("key", "cmd+a")
            s.post("text", "Replacement")
            assert s.post("state")["preview"]["count"] == 3
            s.post("command", "build.toggle_automatic_compilation")
            assert rendered(s, 1) == 1
            s.post("key", "cmd+a")
            s.post("text", path.read_text())
            assert rendered(s, 1) == 1
            s.post("command", "tabs.use_for_preview")
            s.post("open", str(child))
            assert rendered(s, 1) == 1
            s.post("key", "cmd+a")
            s.post("text", "A\n\n#pagebreak()\n\nB")
            assert rendered(s, 2) == 1
            assert child.read_text() == "Chapter"
            assert list(root.glob("*.png")) == [sentinel] and sentinel.read_bytes() == b"keep"
            assert not list(root.glob("*.pdf"))
            print("PASS", viewer, "pause, resume, shrink, pinned include and private output", flush=True)
            s.post("quit")
            s.post("button", "Discard")
            assert app.wait(timeout=8) == 0
            trace = evidence.read_text()
            assert "tinymist.location" in trace and "tinymist.jump" in trace and "ui.preview.bounds" in trace
            assert source not in trace and str(path) not in trace
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=5)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--binary", type=Path, default=ROOT / "blood/out/tiptoptyp-dev")
    args = p.parse_args()
    for mode in ["partial", "interactive"]:
        trial(args.binary.resolve(), mode)
