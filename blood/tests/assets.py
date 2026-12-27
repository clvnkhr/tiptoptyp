"""Use the existing PDF and PNG journey fixtures with local Blood UI events."""
import argparse
import hashlib
import json
import subprocess
import sys

from document import ROOT, EVIDENCE, configure, wait_for, workspace

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_asset_layout_journeys import pdf_fixture
from desktop_ui_image_journeys import ORIGINAL_PIXELS, dark_pixels, image_fixture

SOURCE = "= Pinned source\n\nSearch only in the source preview.\n#pagebreak()\n= Last sheet\n"
PROFILE = {"interface_theme": "Light", "ltex": {"enabled": False}}


def page_ready(s, name="documentPreview", n=1):
    wait_for(f"{name} page {n}", lambda: (p := s.post("state")[name])["painted"] and p["page"] == n)


def stable(s, owner, asset, mode):
    def check():
        state = s.post("state")
        controls = s.controls()
        assert state["chrome"]["preview_owner"] == owner and state["owner"] == asset != owner
        assert len(state["chrome"]["tabs"]) == 2 and "source" not in controls
        for key, expected in (("asset", mode != "Preview"), ("preview", mode != "Code"), ("split.preview", mode == "Split")):
            assert (key in controls) == expected, (key, mode, list(controls))
        return (state["chrome"]["layout"] == mode
                and state["assetPreview"]["painted"] == (mode != "Preview")
                and state["documentPreview"]["painted"] == (mode != "Code"))
    wait_for(mode, check)
    for _ in range(5):
        assert check()


def pdf_layout(opts):
    encoded = pdf_fixture()
    with workspace("layout-beside.typ", SOURCE, opts, files={"opened.pdf": encoded}, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        owner = s.post("state")["owner"]
        s.trigger("tabs.use_for_preview")
        pdf = s.path.parent / "opened.pdf"
        s.post("open", str(pdf))
        s.renderer("PDFium")
        asset = s.post("state")["owner"]
        stable(s, owner, asset, "Split")
        for cycle in range(2):
            for mode in ("Code", "Preview", "Split"):
                if mode != "Split":
                    s.button("preview.restore" if mode == "Code" else "asset.restore")
                s.button("view.layout")
                wait_for("layout picker", lambda: s.menu_open("Layout"))
                s.button(mode + " view")
                stable(s, owner, asset, mode)
                assert "asset.drag" not in s.controls() and "preview.drag" not in s.controls()
        for shortcut, mode in (("cmd+2", "Code"), ("cmd+4", "Preview"), ("cmd+3", "Split")):
            s.key(shortcut)
            stable(s, owner, asset, mode)
        s.post("focus", "asset")
        s.key("cmd+f")
        s.post("text", "layout")
        s.post("focus", "preview")
        s.key("cmd+f")
        s.post("text", "Last sheet")
        wait_for("independent text layers", lambda: all(s.post("state")[k]["search"]["count"] == 1
                                                         for k in ("assetPreview", "documentPreview")))
        s.key("enter")
        page_ready(s, n=2)
        assert s.post("state")["assetPreview"]["page"] == 1
        if opts.capture:
            s.snapshot("opened-PDF-beside-source")
        assert pdf.read_bytes() == encoded
        s.key("cmd+w")
        page_ready(s, n=2)
        assert s.source() == SOURCE and s.post("state")["owner"] == owner
    print("PASS PDF layout picker and shortcuts, separate controls, search, hidden panes and original bytes", flush=True)


def setting(s, key, choice=None):
    s.key("cmd+,")
    wait_for("Settings", lambda: s.focused("Settings"))
    s.post("text", key)
    s.key("enter")
    if choice:
        s.button(choice)
    s.key("cmd+w")


def images(opts):
    encoded = image_fixture()
    stamp = hashlib.sha256(encoded).hexdigest()
    profile = dict(PROFILE, document_theme="Dark", dark_images=False)
    with workspace("color-beside.typ", SOURCE, opts, files={"drawing.png": encoded}, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.trigger("tabs.use_for_preview")
        path = s.path.parent / "drawing.png"
        s.post("open", str(path))
        s.renderer("Image")
        page_ready(s)
        first = s.post("state")["documentPreview"]

        def verify(dark, label=None):
            assert s.post("state")["documentPreview"]["presented"], "pinned page disappeared during image update"
            wait_for("image pixels", lambda: (v := s.post("image"))["ready"] and v["dark"] == dark)
            page_ready(s)
            state = s.post("image")
            assert state["sample"] == (dark_pixels(ORIGINAL_PIXELS) if dark else ORIGINAL_PIXELS), state
            assert hashlib.sha256(path.read_bytes()).hexdigest() == stamp
            if opts.capture and label:
                s.snapshot(label)

        verify(False, "original")
        for i in range(2):
            s.button("image.dark")
            verify(True, "dark" if not i else None)
            s.button("image.dark")
            verify(False)
        assert s.post("state")["documentPreview"]["requests"] == first["requests"]
        setting(s, "dark_images")
        verify(True)
        setting(s, "document_theme", "Light pages")
        verify(False, "light")
        assert s.post("image")["enabled"]
        setting(s, "document_theme", "Dark pages")
        verify(True)
        s.button("image.dark")
        verify(False)
        setting(s, "document_theme", "Follow interface")
        verify(False)
        config = json.loads(json.loads((s.path.parent / "prefs/app.ron").read_text())["tiptoptyp.settings.v1"])
        assert config["dark_images"] is False and config["document_theme"] == "FollowInterface"
        rasters = s.post("state")["assetPreview"]["requests"]
        s.button("image.zoom-in")
        assert not s.post("image")["fit"]
        s.button("image.zoom-out")
        s.button("image.fit")
        assert s.post("image")["fit"]
        s.button("preview.restore")
        s.button("preview.popout")
        page_ready(s)
        for _ in range(8):
            assert "image.dark" in s.controls() and "split.preview" not in s.controls()
            verify(False)
        assert s.post("state")["assetPreview"]["requests"] == rasters
        s.post("preview-window", "close")
        page_ready(s)
        s.key("cmd+w")
        assert s.source() == s.path.read_text() == SOURCE
    trace = (EVIDENCE / "journey-color-beside.typ.log").read_text()
    assert "ui.asset.bounds" in trace and "ui.preview.bounds" in trace and "popout=true" in trace
    print("PASS exact straight RGBA, image toggles, three page modes, texture reuse, independent popout and unchanged files", flush=True)


def decoder(opts):
    original = image_fixture()
    for width, height, data, valid in ((520, 340, original, True), (521, 340, original, False),
                                        (520, 340, original[:len(original)//2], False), (2**32, 2, b"", False)):
        p = subprocess.run([opts.binary, "--image-worker", str(width), str(height)], input=data, capture_output=True, timeout=5)
        assert (p.returncode == 0) == valid, (width, height, len(data), p.returncode)
        if valid:
            assert len(p.stdout) == 4*width*height and list(p.stdout[:16]) == ORIGINAL_PIXELS
        else:
            assert not p.stdout
    print("PASS decoder dimensions, short input, corruption and size limits", flush=True)


if __name__ == "__main__":
    args = configure(argparse.ArgumentParser())
    decoder(args)
    pdf_layout(args)
    images(args)
