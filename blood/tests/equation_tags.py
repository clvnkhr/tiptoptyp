"""Printed (non-link) equation numbers in PDF and interactive previews."""

import argparse
import time

from document import configure, wait_for, workspace
from resize import settled


TEX = r"""% !TEX program = pdflatex
\documentclass{article}
\usepackage{amsmath,hyperref}
\begin{document}
\section{Energy}
A prose (1). See \eqref{eq:main} and \ref{eq:extra}.
\begin{equation}
  E=mc^2 \label{eq:main}
\end{equation}
And more prose.
\begin{align}
  a&=1 \label{eq:extra}\\
  b&=2 \label{eq:last}
\end{align}
Once more \eqref{eq:main}.
\end{document}
"""
TYP = r"""#set page(width: 360pt, height: 480pt, margin: 32pt)
#set math.equation(numbering: "(1)")
= Energy
A prose (1). Compare @energy and @other.

$ E = m c^2 $ <energy>

More text
$ x = 2 $ <other>

Finally @energy.
"""

PROFILE = {
    "tex": {"build_engine": "pdf-latex", "build_driver": "latexmk"},
    "ltex": {"enabled": False},
    "floating_status_history": False,
    "hover_delay_ms": 80,
    "auto_save": False,
}


def exercise(opts, mode):
    typ = mode == "typ"
    left = mode == "plain"
    renderer = "Tinymist" if typ and opts.interactive else "PDFium"
    source = TYP if typ else TEX
    if left:
        source = source.replace("amsmath,hyperref", "amsmath").replace(
            "documentclass{", "documentclass[leqno]{"
        )
    files = {}
    label = "<energy>" if typ else r"\label{eq:main}"
    target = source
    if mode == "included":
        start = source.index(r"\begin{equation}")
        end = source.index("And more")
        target = source[start:end]
        files["chapter.tex"] = target
        source = source[:start] + "\\input{chapter}\n" + source[end:]
    filename = "tags.typ" if typ else "tags.tex"
    theme = "ocean-light" if left or opts.interactive else "blood-dark"
    with workspace(
        filename,
        source,
        opts,
        files=files,
        profile=PROFILE,
        extra=("--ui-theme", theme),
    ) as s:
        s.post("resize", 1420, 868)
        s.renderer(renderer)
        settled(s, 1)
        wait_for(
            "compiled label directory", lambda: s.post("tex-hints")["compiled"], 20
        )
        for detached in (False, True):
            if detached:
                s.trigger("preview.popout")
            g = settled(s, 1, detached)

            def send(*args):
                return s.post("preview-window", *args) if detached else s.post(*args)

            def find(name):
                return [
                    c
                    for c in send("controls")["controls"]
                    if c["name"] == "preview.link." + name
                ]

            def at(x, y):
                p = next(
                    c for c in send("controls")["controls"] if c["name"] == "preview"
                )
                f = g["pages"][0]
                return (
                    p["x"] - p["width"] / 2 + f["x"] + x * g["scale"],
                    p["y"] - p["height"] / 2 + f["y"] + y * g["scale"],
                )

            def move(h):
                send("hover", h["x"], h["y"])

            # Start cold, before any PDF annotation enumeration for Tinymist.
            if typ and not detached:
                send("hover", *at(321, 76))
                wait_for(
                    "one stationary move is enough",
                    lambda: send("links")["kind"] == "equation",
                    20,
                )
                send("hover", 1, 1)
            n = 2 if typ else 3
            wait_for("one hit per printed tag", lambda: len(find("equation")) == n, 15)
            hits = sorted(find("equation"), key=lambda h: h["y"])
            assert hits[0]["hint"] == label, hits
            assert (hits[0]["x"] < at(300, 0)[0]) == left
            if typ:
                assert abs(hits[0]["x"] - at(321, 76)[0]) < 3
                assert abs(hits[0]["y"] - at(321, 76)[1]) < 3
            initial = s.selection()
            send("hover", *at(76 if typ else 177, 54 if typ else 154))
            time.sleep(0.14)
            assert not send("links")["visible"], "ordinary prose (1) became a tag"
            move(hits[0])
            send("hover", 1, 1)
            time.sleep(0.14)
            assert not send("links")["visible"], "departed hover resurrected"
            move(hits[0])
            wait_for(
                "first of adjacent tags", lambda: send("links")["kind"] == "equation"
            )
            move(hits[1])
            wait_for(
                "adjacent tag replaces card",
                lambda: send("links")["anchor"] == hits[1]["hint"],
            )
            send("hover", 1, 1)
            for hit, count in zip(hits, (2, 1, 0)):
                move(hit)
                wait_for(
                    "tag and reference count",
                    lambda: send("links")["anchor"] == hit["hint"] and find("label"),
                )
                header = find("label")[0]
                assert hit["hint"] in header["hint"]
                assert (
                    f"{count} reference" + ("" if count == 1 else "s") in header["hint"]
                ), header
                assert s.selection() == initial and send("geometry")["top"] == g["top"]
                if count == 2 and opts.capture:
                    print(
                        "Capture",
                        renderer,
                        mode,
                        "detached" if detached else "docked",
                        send("snapshot")["path"],
                        flush=True,
                    )
                move(header)
                assert send("links")["ready"]
                close = find("close")[0]
                send("click", close["x"], close["y"])
                assert not send("links")["visible"] and s.selection() == initial
            move(hits[0])
            wait_for(
                "tag to navigate", lambda: send("links")["ready"] and find("label")
            )
            if detached:
                card = find("label")[0]
                send("click", card["x"], card["y"])
                wait_for(
                    "navigate to exact definition",
                    lambda: s.selection() == [target.index(label), 0],
                )
                assert s.source() == target and not send("links")["visible"]
            else:
                send("hover", 1, 1)
        s.post("preview-window", "close")
        detached = False
        if typ or mode == "tex":
            old_ticket = s.post("tex-hints")["ticket"]
            fresh = "renamed" if typ else "eq:renamed"
            key = "energy" if typ else "eq:main"
            edited = source.replace(key, fresh)
            s.replace(edited)
            s.renderer(renderer)
            g = settled(s, 1)
            wait_for(
                "new label owner",
                lambda: (
                    s.post("tex-hints")["ticket"] != old_ticket
                    and s.post("tex-hints")["compiled"]
                ),
                20,
            )
            s.post("hover", *at(321, 76) if typ else at(470, 166))
            wait_for(
                "replace old tag",
                lambda: any(
                    fresh in c["hint"]
                    for c in s.post("controls")["controls"]
                    if c["name"] == "preview.link.equation"
                ),
                20,
            )
            assert not any(
                c["hint"] == label
                for c in s.post("controls")["controls"]
                if c["name"] == "preview.link.equation"
            )
            s.key("cmd+z")
            assert s.source() == source
        assert s.path.read_text() == source
        print(
            "PASS",
            renderer,
            mode,
            "printed tags, counts, dismissal and exact source jump in both hosts",
            flush=True,
        )


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    for scenario in (
        ["typ"] if options.interactive else ["tex", "plain", "included", "typ"]
    ):
        exercise(options, scenario)
