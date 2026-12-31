"""Exercise the maintained gallery's themes through the actual window picker."""
import argparse
import json
from document import ROOT, configure, workspace, wait_for
from resize import settled
from scenes import region
from window_alignment import SOURCE, PROFILE, frame_check, pixels


def luminance(hex_color):
    def linear(n):
        c = n/255.0
        return c/12.92 if c <= .04045 else ((c+.055)/1.055)**2.4
    return sum(linear(n)*weight for n, weight in zip(bytes.fromhex(hex_color[1:]), (.2126, .7152, .0722)))


def check_error(s, opts, theme):
    source = "= Sample\n\n#let value = missing(42)\n"
    s.replace(source)

    def live_error():
        return next((v for k, v in s.controls().items() if k.startswith("editor.error.")
                     and "unknown variable" in v["hint"]), None)

    wait_for("live Blood theme error", live_error, 20)
    s.select(source.index("missing"))
    box = live_error()
    info = s.post("editor")
    caret = s.post("ime")
    shot = s.post("snapshot")
    if opts.capture:
        print("Capture", theme["id"], "error", shot["path"], flush=True)
    assert shot["frame"]["palette"] == theme["id"] and caret["enabled"] and box
    image = pixels(opts.binary, shot)
    colors = theme["colors"]
    red = bytes.fromhex(colors["error"][1:]) + b"\xff"
    text = bytes.fromhex(colors["heading"][1:]) + b"\xff"
    x = box["x"] - box["width"]/2
    y = box["y"] - box["height"]/2
    marker = region(image, (x, y, 16, box["height"]))
    label = region(image, (x+22, y, box["width"]-22, box["height"]))
    line = region(image, (caret["x"], caret["y"]+info["lineHeight"]-3, 7*info["cellWidth"], 3))
    assert marker.count(red) >= 8 and line.count(red) >= 20, (theme["id"], marker.count(red), line.count(red))
    assert label.count(text) >= 5, (theme["id"], label.count(text), label.count(red))


def gallery(opts):
    manifest = ROOT / "docs/ui-snapshots/gallery-manifest.tsv"
    names = [line.split("\t")[1] for line in manifest.read_text().splitlines() if line.startswith("theme\t")]
    themes = json.loads((ROOT / "blood/resources/themes.json").read_text())
    lookup = {theme["id"]: theme for theme in themes}
    assert len(names) == len(set(names)) == 32
    names.extend(("blood-light", "blood-dark"))
    assert len(names) == len(themes) and set(names) == set(lookup)
    for slug in ("blood-light", "blood-dark"):
        palette = lookup[slug]
        assert palette["family"] == "Blood" and palette["dark"] == slug.endswith("dark")
        colors = palette["colors"]
        assert set(colors) == set(lookup["tiptop-light"]["colors"])
        # Blood's --bs-red stays exact on solid controls. Test the warmer
        # text colors against the editor, panel and dropdown backgrounds.
        assert colors["accent"] == colors["caret"] == colors["selection"] == colors["error"] == "#dc1f3a"
        assert colors["background"] == ("#300610" if palette["dark"] else "#fff4ed")
        assert 1.05/(luminance(colors["accent"])+.05) >= 4.5
        for key, color in colors.items():
            if key in {"background", "surface", "elevated_surface", "border", "selection", "current_line"}:
                continue
            ink = luminance(color)
            # The solid red is graphical. check_error verifies that small
            # labels actually render with the 4.5:1 heading ink.
            minimum = 3.0 if key in {"accent", "caret", "error"} else 4.5
            for surface in ("background", "surface", "elevated_surface"):
                base = luminance(colors[surface])
                assert (max(ink, base)+.05)/(min(ink, base)+.05) >= minimum, (slug, key, surface)
    frames = []
    with workspace("theme-fixture.typ", SOURCE, opts, profile=dict(PROFILE, auto_save=False, english_grammar=False)) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        selection = s.selection()
        for slug in names:
            theme = lookup[slug]
            s.trigger("window.theme")
            s.post("text", slug)
            s.key("enter")
            # A retained page can still be visible while its new palette is rendering.
            s.post("wait", "preview", 30000)
            page = settled(s, 1)["pages"][0]
            controls = s.post("controls")["controls"]
            event = s.post("snapshot")
            f = event["frame"]
            assert f["palette"] == slug and f["backdrop"]["dark"] == theme["dark"], (slug, f)
            assert f["transparent"] and f["materials"] == 1 and not f["conflicts"] and not f["unifiedToolbar"], f
            sample = dict(event, label=slug, background=theme["colors"]["background"], paperBounds=page)
            if theme["family"] == "Blood":
                sample["logo"] = theme["colors"]["heading"]
            frames.append((sample, controls, ""))
        assert s.selection() == selection and s.path.read_text() == s.source() == SOURCE
        for slug in ("blood-light", "blood-dark"):
            s.trigger("window.theme")
            s.post("text", slug)
            s.key("enter")
            check_error(s, opts, lookup[slug])
            s.replace(SOURCE)
            s.post("wait", "preview", 30000)
    frame_check(opts, frames, "theme-gallery")
    print("PASS", len(names), "palettes, light and dark appearance, RGB and alpha, fixed material count, error contrast and markers", flush=True)


if __name__ == "__main__":
    gallery(configure(argparse.ArgumentParser()))
