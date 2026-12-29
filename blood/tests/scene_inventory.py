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
from scenes import region
from window_alignment import pixels


def icon_sheet(binary, path):
    event = {"path": str(path), "frame": {"size": [1400, 900], "scale": 2}}
    image = pixels(binary, event)
    for dx, side in [(2, 18), (36, 60)]:
        distinct = set()
        for i in range(48):
            x = 32 + (i % 6)*224 + dx
            y = 69 + (i // 6)*80 + 40 - side/2
            data = region(image, (x, y, side, side))
            distinct.add(data)
            ink = [j for j, channel in enumerate(data[0::4]) if abs(channel-image[0][0]) > 40]
            assert len(ink) > side, (path, i, side, len(ink))
            # The symbols must fit the reference box, even at 4x.
            w = side*2
            xs, ys = [j % w for j in ink], [j // w for j in ink]
            assert min(xs) > 0 and min(ys) > 0 and max(xs) < w-1 and max(ys) < w-1, (path, i, side)
            assert abs((max(xs)+min(xs)+1)/2-side) < side/5, (path, i, side)
            assert abs((max(ys)+min(ys)+1)/2-side) < side/5, (path, i, side)
        assert len(distinct) == 48, (path, side, len(distinct))
    for x, y, side in [(392, 789, 32), (502, 741, 128)]:
        release, dev = [region(image, (x+offset, y, side, side)) for offset in (0, 672)]
        assert release != dev and len(set(release)) > 24 and len(set(dev)) > 24, (path, side)
    print("PASS 48 distinct symbols at two sizes and four application icon assets", flush=True)


def inventory(opts):
    binary = hashlib.sha256(opts.binary.read_bytes()).hexdigest()
    names = json.loads(subprocess.check_output([opts.binary, "scenes"], timeout=5))
    assert len(names) >= 74 and len(set(names)) == len(names)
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
        reports = [json.loads(line) for line in run.stderr.splitlines() if line.startswith('{"page"')]
        if reports:
            entry.update(renderer=reports[-1]["renderer"], painted=reports[-1]["painted"])
        if scene in ("pdfium-preview", "preview-controls", "pdfium-reveal", "tabs-pdf"):
            assert entry.get("painted") and entry["renderer"] == "PDFium", entry
        if scene in ("main", "preview-window", "preview-native-window"):
            expected = "Tinymist" if opts.interactive or scene == "preview-native-window" else "PDFium"
            assert entry.get("painted") and entry["renderer"] == expected, entry
        # main with --pdfium intentionally shows the same split as pdfium-preview.
        if scene not in ("main", "pdfium-preview"):
            assert entry["sha256"] != entries["main"]["sha256"], (scene, "plain editor capture")
        if scene == "icons":
            icon_sheet(opts.binary, file)
        entries[scene] = entry
        if opts.capture:
            print("Capture", scene, file, flush=True)
    for kind in ("table-editor", "table-editor-tex"):
        assert entries[kind]["dimensions"][0] > entries[kind+"-narrow"]["dimensions"][0]
    out = EVIDENCE / f"scenes-{renderer}.json"
    assert hashlib.sha256(opts.binary.read_bytes()).hexdigest() == binary, "Build changed during capture"
    out.write_text(json.dumps({"binary": binary, "theme": theme, "scenes": entries}, indent=2))
    print("PASS", renderer, len(entries), "named offscreen scenes and detached preview bounds", out)


if __name__ == "__main__":
    inventory(configure(argparse.ArgumentParser()))
