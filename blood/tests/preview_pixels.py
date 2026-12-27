"""Compare painted page coordinates with ink in Blood UI viewport captures."""
import argparse
from pathlib import Path
import struct
import subprocess
from document import configure, workspace
from resize import settled

MARK = ("#set page(width: 400pt, height: 1200pt, margin: 0pt)\n"
        "#place(top + left, dx: 180pt, dy: 465pt, rect(width: 40pt, height: 30pt, fill: black, stroke: none))\n")
PROFILE = {"ltex": {"enabled": False}, "interface_theme": "Light", "document_theme": "Light",
           "comfy_text": False, "comfy_background": False}


def pixels(s, opts, label, box, geometry):
    state = s.post("state")
    path = Path(s.post("snapshot")["path"])
    blob = path.read_bytes()
    assert blob.startswith(b"\x89PNG")
    width, height = struct.unpack(">II", blob[16:24])
    scale = width / state["window"]["size"][0]
    data = subprocess.check_output([opts.binary, "--image-worker", str(width), str(height)], input=blob, timeout=10)
    assert len(data) == width * height * 4
    x0 = (box["x"] - box["width"]/2)*scale
    y0 = (box["y"] - box["height"]/2)*scale
    left = round(x0) + 10
    right = round(x0 + box["width"]*scale) - 24
    xs, ys = [], []
    for row in range(round(y0)+8, round(y0+box["height"]*scale)-8):
        # Only solid black ink. The toolbar and scroll thumb use the theme.
        line = data[(row*width+left)*4:(row*width+right)*4:4]
        indices = [i for i, value in enumerate(line) if value < 30]
        if indices:
            xs.extend((left+indices[0], left+indices[-1]))
            ys.append(row)
    assert xs and ys, (label, path)
    cx = ((min(xs) + max(xs) + 1)/2-x0)/scale
    cy = ((min(ys) + max(ys) + 1)/2-y0)/scale
    r = geometry["pages"][0]
    ex = r["x"] + 200*geometry["scale"]
    ey = r["y"] + 480*geometry["scale"]
    err = max(abs(cx-ex), abs(cy-ey))
    assert err <= 1.1, (label, err, cx, cy, ex, ey, path)
    assert abs((max(xs)-min(xs)+1)/scale - geometry["scale"] * 40) <= 2.1
    if opts.capture:
        print("Capture", label, path, flush=True)
    return err


def check(opts):
    with workspace("preview-pixels.typ", MARK, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        box = s.controls()["preview"]
        s.post("focus", "preview")
        first = settled(s, 1)
        worst = pixels(s, opts, "top", box, first)
        s.post("wheel", 0, 420)
        scrolled = settled(s, 1)
        assert scrolled["top"] == 420 and scrolled["requests"] == first["requests"]
        worst = max(worst, pixels(s, opts, "scroll", box, scrolled))
        s.post("wheel", 0, -48, box["x"]+70, box["y"]+45, "cmd")
        worst = max(worst, pixels(s, opts, "zoom", box, settled(s, 1)))
        s.post("wheel", 84, 17)
        worst = max(worst, pixels(s, opts, "pan", box, settled(s, 1)))
        s.post("wheel", -50, 16)
        worst = max(worst, pixels(s, opts, "reverse-pan", box, settled(s, 1)))
        assert s.source() == s.path.read_text() == MARK
    print(f"PASS five app-only Metal captures, worst measured ink error {worst:.3f} pt", flush=True)


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
