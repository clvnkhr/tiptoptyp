"""Open a PDF on its own and aim at its printed text, independent of link hit boxes."""
import argparse
import json
from pathlib import Path
import tempfile
import time

from document import configure, opened, wait_for
from scenes import region
from window_alignment import pixels

# Positions in the first page's *displayed* crop, measured from its top edge.
LINKS = [
    ("Energy estimate", "/Dest (cite.0@Energy)"),
    ("Proof", "/A << /S /GoTo /D [4 0 R /FitH {top}] >>"),
    ("Figure", "/Dest [4 0 R /FitR 42 {bottom} 410 {top}]"),
    ("Next page", "/A << /S /URI /URI (#page=2) >>"),
    ("Named reference", "/A << /S /URI /URI (#nameddest=cite.0%40Energy) >>"),
    ("Missing", "/A << /S /URI /URI (#page=3) >>"),
    ("Different file", "/A << /S /GoToR /F (elsewhere.pdf) /D [1 /Fit] >>"),
]


def fixture(rotated):
    # Neither page one nor its link rectangles have a zero-based coordinate system.
    crop = "40 40 680 520" if rotated else "80 40 560 680"
    matrix = "0 1 -1 0 680 40" if rotated else "1 0 0 1 80 40"
    # Page two has its own independent crop. A wrong origin renders white
    # instead of the blue paragraph even when the right page is selected.
    offset = 300 if rotated else 0
    objects = [
        f"<< /Type /Catalog /Pages 2 0 R /Names << /Dests << /Names [(cite.0@Energy) [4 0 R /XYZ 42 {125+offset} null]] >> >> >>",
        "<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] /Resources << /Font << /F1 5 0 R >> >> >>",
        f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 720 720] /CropBox [{crop}] /Rotate {90 if rotated else 0} "
        "/Contents 6 0 R /Annots [" + " ".join(f"{i+8} 0 R" for i in range(len(LINKS))) + "] >>",
        f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 480 940] /CropBox [0 {offset} 480 {640+offset}] /Contents 7 0 R >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ]
    page = f"{matrix} cm\nBT /F1 19 Tf 42 599 Td (Contents) Tj ET\n0.08 0.32 0.66 rg\n"
    annotations = []
    for i, (label, action) in enumerate(LINKS):
        action = action.format(top=125+offset, bottom=65+offset)
        y = 564 - 33*i
        page += f"BT /F1 13 Tf 42 {y} Td ({label}) Tj ET\n"
        box = (680-y-12, 82, 680-y+3, 182) if rotated else (122, y+37, 222, y+52)
        annotations.append("<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [" +
                           " ".join(map(str, box)) + f"] {action} >>")
    for text in (page, f"1 0 0 1 0 {offset} cm\nBT /F1 19 Tf 42 599 Td (Results) Tj ET\n0.08 0.32 0.78 rg 42 65 368 60 re f\n"
                       "1 1 1 rg BT /F1 16 Tf 58 91 Td (Energy estimate) Tj ET\n"):
        objects.append(f"<< /Length {len(text)} >>\nstream\n{text}endstream")
    objects.extend(annotations)
    result = "%PDF-1.7\n"
    offsets = ["0000000000 65535 f \n"]
    for i, obj in enumerate(objects, 1):
        offsets.append(f"{len(result):010d} 00000 n \n")
        result += f"{i} 0 obj\n{obj}\nendobj\n"
    xref = len(result)
    result += f"xref\n0 {len(offsets)}\n" + "".join(offsets)
    return (result + f"trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").encode()


def exercise(opts, rotated=False):
    with tempfile.TemporaryDirectory(prefix="ttt reader ") as folder:
        root = Path(folder).resolve()
        path = root / ("Rotated.pdf" if rotated else "Reader.pdf")
        path.write_bytes(fixture(rotated))
        (root / "prefs").mkdir()
        settings = {"hover_delay_ms": 120, "document_theme": "Light", "comfy_background": False}
        (root / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(settings)}))
        with opened(path, opts, root, extra=("--ui-theme", "ocean-light")) as s:
            s.post("resize", 1210, 840)
            s.renderer("PDFium")
            assert not s.post("state")["chrome"]["preview_owner"] and "source" not in s.controls()

            def links():
                return s.post("links", "asset")

            wait_for("standalone PDF annotations", lambda: links()["count"] and not links()["busy"])
            area = s.controls()["asset"]
            geometry = s.post("geometry", "asset")
            page = geometry["pages"][0]

            def point(i):
                return (area["x"] - area["width"]/2 + page["x"] + 54*geometry["scale"],
                        area["y"] - area["height"]/2 + page["y"] + (72 + 33*i)*geometry["scale"])

            def hover(i):
                x, y = point(i)
                s.post("pointer", "move", x, y)
                started = links()
                assert started["busy"] or started["visible"], (LINKS[i], started)
                wait_for(LINKS[i][0], lambda: links()["ready"])
                card = links()
                assert s.post("links")["visible"]
                assert card["page"] == 2 and card["kind"] == "destination", card
                controls = s.controls()
                assert "asset.link.jump" in controls and "asset.link.destination" in controls
                assert not any("asset.link."+key in controls for key in ("source", "label", "bibliography"))
                assert s.post("geometry", "asset")["top"] == geometry["top"]
                return card

            if opts.capture:
                s.snapshot("PDF alone")
            s.post("pointer", "move", *point(0))
            s.post("pointer", "move", area["x"], area["y"])
            time.sleep(.22)
            assert not links()["visible"] and not links()["busy"]
            for i in range(5):
                card = hover(i)
                if i == 3:
                    assert card["viewport"]["top"] == 0
                else:
                    assert card["viewport"]["top"] > .45, (LINKS[i], card)
                if i == 0:
                    assert card["anchor"] == "cite.0@Energy"
                    snap = s.post("snapshot")
                    if opts.capture:
                        print("Capture standalone destination", snap["path"], flush=True)
                    viewer = s.controls()["asset.link.viewer"]
                    crop = region(pixels(opts.binary, snap), [viewer["x"]-130, viewer["y"]-14, 260, 145])
                    assert sum(crop[k] < 100 and crop[k+2] > 160 for k in range(0, len(crop), 4)) > 6000
                    s.post("wheel", 0, -26, viewer["x"], viewer["y"])
                    assert links()["viewport"]["width"] < .95
                s.key("escape")
                assert not links()["visible"]
            assert links()["count"] == 5, [h for h in s.post("controls")["controls"] if ".link." in h["name"]]
            for index in (5, 6):
                s.post("pointer", "move", *point(index))
                assert not links()["busy"] and not links()["visible"]
            hover(1)
            if rotated:
                s.post("click", *point(1))
            else:
                s.button("asset.link.jump")
            wait_for("jump within original PDF", lambda: (g := s.post("geometry", "asset"))["ready"] and g["page"] == 2)
            # A jump to the top of page two would leave the proof offscreen.
            dest = s.post("geometry", "asset")
            row = next(p for p in dest["pages"] if p["page"] == 2)
            assert 0 < row["y"] + 515*dest["scale"] < dest["height"], dest
            assert not links()["visible"] and path.read_bytes() == fixture(rotated)
            print("PASS", path.name, "printed positions, cropped destinations, fragments, cancel, zoom and PDF navigation")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    for rotate in (False, True):
        exercise(options, rotate)
