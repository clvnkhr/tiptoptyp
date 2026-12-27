"""Compare painted page coordinates with ink in Blood UI viewport captures."""
import argparse
from pathlib import Path
import struct
import subprocess
from document import configure, workspace
from resize import settled
from preview_find import matches

MARK = ("#set page(width: 400pt, height: 1200pt, margin: 0pt)\n"
        "#place(top + left, dx: 180pt, dy: 465pt, rect(width: 40pt, height: 30pt, fill: black, stroke: none))\n")
PROFILE = {"ltex": {"enabled": False}, "interface_theme": "Light", "document_theme": "Light",
           "comfy_text": False, "comfy_background": False}


FINE = """#set page(width: 400pt, height: 1000pt, margin: 0pt)
#for i in range(80) {
  place(top + left, dx: 168pt + i * 0.8pt, dy: 165pt,
        rect(width: 0.4pt, height: 220pt, fill: black, stroke: none))
}
#place(top + left, dx: 35pt, dy: 70pt, [Zoom search])
"""


def capture(s, opts, label):
    state = s.post("state")
    path = Path(s.post("snapshot")["path"])
    blob = path.read_bytes()
    assert blob.startswith(b"\x89PNG")
    width, height = struct.unpack(">II", blob[16:24])
    scale = width / state["window"]["size"][0]
    data = subprocess.check_output([opts.binary, "--image-worker", str(width), str(height)], input=blob, timeout=10)
    assert len(data) == width * height * 4
    if opts.capture:
        print("Capture", label, path, flush=True)
    return path, data, width, scale


def pixels(s, opts, label, box, geometry):
    path, data, width, scale = capture(s, opts, label)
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


def stripes(s, opts, g):
    box = s.controls()["preview"]
    path, data, width, scale = capture(s, opts, f'{g["ppi"]} ppi')
    middle = round(box["y"]*scale)*width + round(box["x"]*scale)
    half = round(34*g["scale"]*scale)
    row = data[(middle-half)*4:(middle+half)*4:4]
    assert min(row) < 80 and max(row) > 190, path
    return sum(a >= 128 > b for a, b in zip(row, row[1:]))


def detail(opts, full):
    name = "detail-full.typ" if full else "detail-partial.typ"
    with workspace(name, FINE, opts, profile=PROFILE, extra=("--interactive",) if full else ()) as s:
        s.renderer("Tinymist")
        s.post("focus", "preview")
        first = settled(s, 1)
        assert first["ppi"] == 144
        original = stripes(s, opts, first)
        for _ in range(5):
            s.key("cmd+alt+plus")
        sharper = settled(s, 1)
        assert sharper["ppi"] == 360 and not sharper["detail_failed"], sharper
        assert sharper["refinements"] == 1 and sharper["admissions"] == first["admissions"] + 1
        zoomed = stripes(s, opts, sharper)
        assert zoomed == 80, (original, zoomed)
        s.key("cmd+f")
        s.post("text", "Zoom search")
        assert matches(s, "Zoom search", 1)["selected"] == 1
        assert settled(s, 1)["requests"] == sharper["requests"]
        s.key("escape")
        s.post("focus", "preview")
        s.key("cmd+alt+0")
        assert settled(s, 1)["requests"] == sharper["requests"]
        s.key("cmd+alt+plus")
        s.key("cmd+2")
        s.key("cmd+3")
        assert settled(s, 1)["refinements"] == 1
        s.select(len(FINE))
        s.post("text", "\\n#pagebreak()\\nNew page")
        s.renderer("Tinymist")
        s.post("focus", "preview")
        s.key("end")
        last = settled(s, 2)
        assert last["ppi"] > 144 and not last["detail_failed"], last
        assert s.path.read_text() == FINE
        s.select(0)
        s.restore()
        s.renderer("Tinymist")
        assert settled(s, 1)["ppi"] > 144
        print(f"PASS {original} lines at fit, {zoomed}/80 after zoom, search, hide, edit and shrink", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    check(options)
    if options.interactive:
        detail(options, False)
        detail(options, True)
