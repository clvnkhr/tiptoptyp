"""Exercise the maintained gallery's themes through the actual window picker."""
import argparse
import json
from document import ROOT, configure, workspace
from window_alignment import SOURCE, PROFILE, frame_check


def gallery(opts):
    manifest = ROOT / "docs/ui-snapshots/gallery-manifest.tsv"
    names = [line.split("\t")[1] for line in manifest.read_text().splitlines() if line.startswith("theme\t")]
    themes = json.loads((ROOT / "blood/resources/themes.json").read_text())
    lookup = {theme["id"]: theme for theme in themes}
    assert len(names) == len(set(names)) == len(themes) and set(names) == set(lookup)
    frames = []
    with workspace("theme-fixture.typ", SOURCE, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        selection = s.selection()
        for slug in names:
            theme = lookup[slug]
            s.trigger("window.theme")
            s.post("text", slug)
            s.key("enter")
            # A retained page can still be visible while its new palette is rendering.
            s.post("wait", "preview", 30000)
            controls = s.post("controls")["controls"]
            event = s.post("snapshot")
            f = event["frame"]
            assert f["palette"] == slug and f["backdrop"]["dark"] == theme["dark"], (slug, f)
            assert f["transparent"] and f["materials"] == 1 and not f["conflicts"] and not f["unifiedToolbar"], f
            frames.append((dict(event, label=slug, background=theme["colors"]["background"]), controls, ""))
        assert s.selection() == selection and s.path.read_text() == s.source() == SOURCE
    frame_check(opts, frames, "theme-gallery")
    print("PASS", len(names), "palettes, light and dark appearance, RGB and alpha, fixed material count", flush=True)


if __name__ == "__main__":
    gallery(configure(argparse.ArgumentParser()))
