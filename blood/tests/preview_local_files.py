"""Project-local URI cards on real preview annotations and PDF tabs."""
import argparse
import subprocess

from assets import page_ready
from document import configure, workspace, wait_for, EVIDENCE
from preview_typst_links import PROFILE
from resize import settled
from scenes import region
from thumbnails import ICON
from window_alignment import pixels

# Relative URLs are compiled from literal source, including encoded paths.
# A red first page and blue second page make the page-number check observable.
PLATES = """#set page(width: 260pt,height: 128pt,margin: 20pt,fill: rgb("#c0183a"))
#set text(fill: white)
= Plate one
#set page(width: 300pt,height: 140pt,margin: 20pt,fill: rgb("#1858c8"))
= Plate two
"""
LINKS = [
    ("plots/mark.png", "Symbol"),
    ("plates.pdf#page=2", "Second plate"),
    ("notes%20a.typ?line=2&column=3", "Working notes"),
    (".private.txt", "Private file"),
    ("alias.txt", "Alias"),
    ("%2e%2e/other.typ", "Outside project"),
    ("bad.bin", "Binary"),
    ("plates.pdf#page=3", "No such page"),
    ("absent.typ", "Missing"),
]
SOURCE = '#set page(width: 360pt,height: 480pt,margin: 32pt)\n= Reference material\n\n' + "".join(
    f'#link("{url}")[{text}]\n\n' for url, text in LINKS)
NOTE = "First line\nα🪴 notes\n" + "☀" * 600 + "\n" + "More\n"*12


def pdf(markup, folder):
    return subprocess.run(["typst", "compile", "--format", "pdf", "-", "-"], cwd=folder, input=markup.encode(),
                          stdout=subprocess.PIPE, check=True, timeout=15).stdout


def exercise(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    files = {"plots/mark.png": ICON, "notes a.typ": NOTE, ".private.txt": "Private",
             "bad.bin": b"a\x00b", "plates.pdf": pdf(PLATES, EVIDENCE), "links.pdf": pdf(SOURCE, EVIDENCE)}
    with workspace("Sources.typ", SOURCE, opts, files=files, profile={**PROFILE, "hover_delay_ms": 90},
                   extra=("--ui-theme", "blood-light"), symlinks={"alias.txt": "notes a.typ"}) as s:
        folder = s.path.parent
        s.post("resize", 1386, 780)
        s.renderer(renderer)
        owner = s.post("state")["owner"]
        surface = "preview"

        def controls(part):
            key = surface + ".link." + part
            return sorted((c for c in s.post("controls")["controls"] if c["name"] == key), key=lambda c: c["y"])

        def status():
            return s.post("links", surface)

        def move(i):
            link = controls("local")[i]
            s.post("hover", 1, 1)
            s.post("hover", link["x"], link["y"])

        def inspect(i, expected):
            move(i)
            wait_for("hover response", lambda: (q := status())["visible"] and not q["busy"])
            q = status()
            assert q["kind"] == expected, (LINKS[i], q)
            assert bool(controls("open")) == q["ready"]
            if not q["ready"]:
                assert s.source() == SOURCE and len(s.post("state")["chrome"]["tabs"]) == 1
                s.key("escape")
                assert not status()["visible"]
                return
            if expected == "text":
                assert q["line"] == 2 and q["rows"] == 8
            else:
                if expected == "pdf":
                    assert (q["page"], q["width"], q["height"]) == (2, 600, 280)
                else:
                    assert (q["width"], q["height"]) == (256, 256)
                snap = s.post("snapshot")
                if opts.capture:
                    print("Capture", renderer, surface, expected, snap["path"], flush=True)
                c = controls("file")[0]
                crop = region(pixels(opts.binary, snap), [c["x"]-88, c["y"]-43, 176, 110])
                count = sum(crop[k] < 145 and crop[k+2] > 175 for k in range(0, len(crop), 4))
                assert count > (60000 if expected == "pdf" else 3000), count
            return controls("open")[0]

        g = settled(s, 1)
        # Ask for the annotation index once in a blank part of the page.
        canvas = s.controls()["preview"]
        s.post("hover", canvas["x"], canvas["y"] - g["scale"]*50)
        wait_for("all local annotations", lambda: len(controls("local")) == len(LINKS))
        for i, reason in enumerate(["blocked", "unreadable", "blocked", "unreadable", "unreadable", "unreadable"], 3):
            inspect(i, reason)
        inspect(0, "image")
        inspect(2, "text")
        header = inspect(1, "pdf")
        s.post("click", header["x"], header["y"])
        page_ready(s, "assetPreview", 2)
        assert s.post("state")["chrome"]["preview_owner"] == owner
        assert (folder / "plates.pdf").read_bytes() == files["plates.pdf"]
        s.key("cmd+w")
        s.renderer(renderer)
        print("PASS", renderer, "local bounds, symlink, hidden, missing, binary, limits, image pixels and exact PDF page", flush=True)
        s.post("open", str(folder / "links.pdf"))
        surface = "asset"
        page_ready(s, "assetPreview")
        wait_for("asset links", lambda: len(controls("local")) == len(LINKS))
        inspect(0, "image")
        header = inspect(2, "text")
        s.post("click", header["x"], header["y"])
        wait_for("source column", lambda: s.source() == NOTE)
        assert s.selection() == [len("First line\nα🪴".encode('utf-16-le')) // 2, 0], s.selection()
        assert s.path.read_text() == SOURCE
        assert (folder / "links.pdf").read_bytes() == files["links.pdf"]
        print("PASS", renderer, "PDF tab excerpt and exact Unicode column with encoded space", flush=True)
    trace = (EVIDENCE / "journey-Sources.typ.log").read_text()
    assert "ui.preview.bounds" in trace and "α🪴" not in trace and "notes a.typ" not in trace


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
