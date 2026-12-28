"""Explicit opt-in only. This test uses the real cursor on a disposable, foreground build."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from document import Document, ROOT, EVIDENCE, wait_for
from tab_strip import hits, order, point
sys.path.insert(0, str(ROOT / "blood"))
from preview_app import seed

OUT = ROOT / "blood/out"


def native(command, *args):
    return json.loads(subprocess.check_output([OUT / "desktop-ui-driver", command, *map(str, args)], timeout=8))


def test(binary, part, renderer, reverse):
    with tempfile.TemporaryDirectory(prefix="ttt window drag ") as d, (EVIDENCE / f"mouse-{renderer[2:]}-{part}.log").open("w") as log:
        home = Path(d) / "user"
        seed(home)
        profile = home / "profile"
        args = [renderer, "--data-dir", profile]
        with subprocess.Popen([binary, "drive", *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log, text=True) as probe:
            try:
                s = Document(probe, home / "Playground/Playground.typ")
                original = order(s)
                assert original == ["Playground.typ", "Notes.typ", "Draft.typ"]
                expected = "Tinymist" if renderer == "--interactive" else "PDFium"
                assert s.post("wait", "preview", 24000)["preview"]["renderer"] == expected
                if part == "gap":
                    last = hits(s, "close")[-1]
                    left = last["x"] + last["width"] / 2
                    right = s.controls()["edit.find"]["x"] - 54
                    assert right - left > 140
                    mid = round((left + right) / 2)
                    start, end = (mid + 40, 16), (mid - 40, 36)
                else:
                    start, end = map(point, hits(s, part)[:2])
                    if reverse:
                        start, end = end, start
                s.post("quit")
                assert probe.wait(timeout=6) == 0
            finally:
                if probe.poll() is None:
                    probe.terminate()

        env = dict(os.environ, TIPTOPTYP_UI_TRACE="1")
        with subprocess.Popen([binary, *args], stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=env) as app:
            try:
                def ready():
                    assert app.poll() is None, app.returncode
                    try:
                        return native("foreground", app.pid)["pid"] == app.pid
                    except subprocess.CalledProcessError:
                        return False
                time.sleep(.35)
                wait_for("foreground", ready, 6)
                wait_for("focused window", lambda: any(w.get("AXFocused") for w in native("windows", app.pid)["windows"]), 5)
                painted = "ui.tinymist.painted" if renderer == "--interactive" else "ui.pdf.painted"
                wait_for(expected, lambda: painted in Path(log.name).read_text(), 25)
                assert "ui.preview.bounds" in Path(log.name).read_text()
                time.sleep(.15)
                frames = json.loads(subprocess.check_output([OUT / "tab-mouse", str(app.pid), *map(str, start + end)], timeout=5))
                print("WindowServer", frames, file=log, flush=True)
                print(expected, part, start, end, "bounds", frames[0], "to", frames[-1], "samples", len(frames), flush=True)
                native("key", app.pid, 12, "cmd")
                assert app.wait(timeout=6) == 0
            finally:
                if app.poll() is None:
                    app.terminate()
        data = json.loads((profile / "app.ron").read_text())
        row = json.loads(data["tiptoptyp.document_windows"])[0]
        tabs = [Path(path).name for path in row["documents"]]
        print("Saved tabs", tabs, "preview", Path(row["preview_file"]).name, flush=True)
        assert Path(row["active_file"]).name == Path(row["preview_file"]).name == original[0]
        assert len(frames) == 14
        if part == "gap":
            assert frames[-1] != frames[0] and tabs == original
        else:
            assert frames == [frames[0]] * len(frames)
            assert tabs == [original[1], original[0], original[2]]
        print("PASS", part, flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--use-mouse", action="store_true", required=True)
    p.add_argument("--binary", type=Path, required=True)
    p.add_argument("--interactive", action="store_true")
    p.add_argument("--reverse", action="store_true")
    p.add_argument("--only", nargs="+", choices=("select", "pin", "close", "gap"))
    opts = p.parse_args()
    print(native("preflight"), flush=True)
    for part in opts.only or ["select", "pin", "close", "gap"]:
        test(opts.binary.resolve(strict=True), part, "--interactive" if opts.interactive else "--pdfium", opts.reverse)
