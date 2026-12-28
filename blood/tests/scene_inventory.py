"""Exercise the named CLI contract with its built-in documents and no desktop access."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess

from document import ROOT, configure
from desktop import EVIDENCE


def inventory(opts):
    names = json.loads(subprocess.check_output([opts.binary, "scenes"], timeout=5))
    assert names and len(set(names)) == len(names)
    renderer = "tinymist" if opts.interactive else "pdfium"
    theme = "ocean-light" if opts.interactive else "forest-dark"
    folder = ROOT / ".tiptoptyp/screenshots/blood"
    entries = {}
    for scene in names:
        run = subprocess.run([opts.binary, "--partial" if opts.interactive else "--pdfium",
                              "--ui-theme", theme, "--ui-snapshot-scene", scene, "--ui-screenshot-exit"],
                             env={**os.environ, "TIPTOPTYP_UI_TRACE": "1"},
                             text=True, capture_output=True, timeout=25)
        assert run.returncode == 0, (scene, run.returncode, run.stderr[-380:])
        file = Path(run.stdout.strip())
        assert file.parent.samefile(folder) and file.suffix == ".png"
        raw = file.read_bytes()
        assert raw.startswith(b"\x89PNG\r\n\x1a\n") and len(raw) > 1024
        entry = {"file": str(file), "dimensions": struct.unpack(">II", raw[16:24]),
                 "sha256": hashlib.sha256(raw).hexdigest(),
                 "bounds": [line for line in run.stderr.splitlines() if line.startswith("ui.preview.bounds")]}
        if scene in ("preview-window", "preview-native-window"):
            assert any("popout=true" in line for line in entry["bounds"]), entry
        elif scene == "main":
            assert entry["bounds"], entry
        # main with --pdfium intentionally shows the same split as pdfium-preview.
        if scene in ("pdfium-preview", "preview-controls", "pdfium-reveal", "tabs-pdf"):
            reports = [json.loads(line) for line in run.stderr.splitlines() if line.startswith('{"page"')]
            assert reports and reports[-1]["painted"] and reports[-1]["renderer"] == "PDFium", run.stderr[-600:]
        if scene not in ("main", "pdfium-preview"):
            assert entry["sha256"] != entries["main"]["sha256"], (scene, "plain editor capture")
        entries[scene] = entry
        if opts.capture:
            print("Capture", scene, file, flush=True)
    for kind in ("table-editor", "table-editor-tex"):
        assert entries[kind]["dimensions"][0] > entries[kind+"-narrow"]["dimensions"][0]
    out = EVIDENCE / f"scenes-{renderer}.json"
    out.write_text(json.dumps({"binary": hashlib.sha256(opts.binary.read_bytes()).hexdigest(),
                               "theme": theme, "scenes": entries}, indent=2))
    print("PASS", renderer, len(entries), "named offscreen scenes and detached preview bounds", out)


if __name__ == "__main__":
    inventory(configure(argparse.ArgumentParser()))
