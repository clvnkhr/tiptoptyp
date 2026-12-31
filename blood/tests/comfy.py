"""Measure actual RGBA coverage, including paper under a translucent gradient."""

import argparse
from collections import Counter
from document import configure, workspace
from resize import settled
from window_alignment import PROFILE, pixels


TYPST = """#set page(width: 400pt, height: 650pt, margin: 32pt)
= Preview

Two lines of text $integral_0^1 x^2 dif x$.

#rect(width: 100pt, height: 46pt, fill: black)
#rect(width: 100pt, height: 46pt, fill: red)
"""
TEX = r"""\documentclass{article}
\usepackage[paperwidth=400pt,paperheight=650pt,margin=32pt]{geometry}
\usepackage{xcolor}
\begin{document}
\section*{Preview}
Two lines of text $\int_0^1 x^2 dx$.\par
\rule{100pt}{46pt} {\color{red}\rule{100pt}{46pt}}
\end{document}
"""


def measure(s, opts, label, shared=True, tinted=False):
    page = settled(s, 1)["pages"][0]
    snap = s.post("snapshot")
    if opts.capture:
        print("Capture", label, snap["path"], flush=True)
    b = snap["frame"]["backdrop"]
    buf, w, h, k = pixels(opts.binary, snap)
    panels = s.controls()
    preview = panels["preview"]
    left = preview["x"] - preview["width"] / 2 + page["x"]
    top = preview["y"] - preview["height"] / 2 + page["y"]

    # Use identical window-space y for both surfaces, also inside a fade.
    def span(cx, y, width):
        offset = (round(k * y) * w + round(k * (cx - width / 2))) * 4
        return Counter(
            buf[i : i + 4] for i in range(offset, offset + 4 * round(k * width), 12)
        )

    samples = []
    for y in (484, 567, 645, 721):
        assert top < y < top + page["h"] and 0 <= left < left + page["w"] <= w / k
        src = span(panels["source"]["x"], y, 300).most_common(1)[0][0]
        paper = span(left + page["w"] / 2, y, 300).most_common(1)[0][0]
        samples.append((tuple(src), tuple(paper)))
        assert src[3] < 255
        if b["start"] == b["end"]:
            assert abs(src[3] - 255 * b["start"]) <= 1, (label, samples, b)
        if shared:
            assert src == paper, (label, samples)
        else:
            assert paper[3] == 255, (label, samples)
            if tinted:
                assert max(paper[:3]) - min(paper[:3]) > 20
    if b["vertical"]:
        assert samples[0][0][-1] != samples[-1][0][-1], samples
    if shared:
        # Text, solid black and red swatches must not fade with the paper.
        ink = Counter()
        for y in range(75, 390, 4):
            ink.update(span(left + page["w"] / 2, y, page["w"] - 30))
        solid = [rgb for rgb, n in ink.items() if rgb[3] == 255 and n > 100]
        assert len(solid) >= 2 and any(max(p[:3]) - min(p[:3]) > 60 for p in solid), (
            solid
        )
    print("PASS", label, samples[0], samples[-1], flush=True)
    return b


def clear_backdrop(opts, engine):
    # The white-layer regression affected the whole workspace and the
    # Settings cards even though the title honored the requested alpha.
    for theme in ("Light", "Dark"):
        for opacity in (0, 10):
            label = f"soft-{theme.lower()}-{opacity}"
            prefs = dict(
                PROFILE,
                interface_theme=theme,
                light_theme={"source": "builtin", "value": "blood-light"},
                dark_theme={"source": "builtin", "value": "blood-dark"},
                comfy_background=True,
                window_background=dict(
                    enabled=True, blur=True, material="SoftBlur",
                    blur_radius=25, opacity_percent=opacity,
                ),
            )
            with workspace("Clear.typ", TYPST, opts, profile=prefs) as s:
                s.renderer(engine)
                b = measure(s, opts, label)
                assert b["frost"] == .5 and b["glass"] == 0
                assert b["start"] == b["end"] == opacity/100
                s.key("cmd+,")
                snap = s.post("snapshot")
                assert snap["frame"]["backdrop"] == b
                if opts.capture:
                    print("Capture", label + "-settings", snap["path"], flush=True)
                buf, w, h, _ = pixels(opts.binary, snap)
                body = Counter(
                    buf[4*(y*w+x)+3]
                    for y in range(h//4, 9*h//10, 4)
                    for x in range(4*w//10, 9*w//10, 4)
                )
                alpha = body.most_common(1)[0][0]
                assert abs(alpha - 255 * b["start"]) <= 1, (label, body.most_common(4))
                s.key("cmd+w")
                assert s.source() == TYPST


def check(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    clear_backdrop(opts, engine)
    for material, alpha, theme in (
        ("SoftBlur", 55, "Dark"),
        ("Glass", 25, "Light"),
        ("Off", 1, "Dark"),
    ):
        window = dict(
            enabled=True,
            blur=material != "Off",
            opacity_percent=alpha,
            material="Glass" if material == "Off" else material,
            blur_radius=50,
        )
        if material == "Glass":
            window.update(transparency_fade="up", opacity_end_percent=92)
        prefs = dict(
            PROFILE,
            interface_theme=theme,
            comfy_background=True,
            comfy_text=True,
            window_background=window,
            tex={"compiler": "Tectonic"},
        )
        with workspace("Comfy.typ", TYPST, opts, profile=prefs) as s:
            s.renderer(engine)
            b = measure(s, opts, material)
            assert b["frost"] == int(material == "SoftBlur")
            assert bool(b["glass"]) == (material == "Glass")
            if material == "SoftBlur":
                for enabled in (False, True):
                    s.trigger("view.comfy_preview")
                    measure(s, opts, "comfy-" + str(enabled), enabled)
            assert s.source() == TYPST
        if material == "Glass":
            custom = TYPST.replace("margin: 32pt", 'margin: 32pt, fill: rgb("#99ccee")')
            with workspace("Fill.typ", custom, opts, profile=prefs) as s:
                s.renderer(engine)
                measure(s, opts, "explicit-color", False, True)
        if not opts.interactive and material == "SoftBlur":
            with workspace("Comfy.tex", TEX, opts, profile=prefs) as s:
                s.renderer("PDFium")
                measure(s, opts, "TeX")


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
