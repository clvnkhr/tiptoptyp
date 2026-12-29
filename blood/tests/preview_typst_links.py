"""Rendered Typst links in a docked preview and its independent window."""
import time

from document import wait_for, workspace
from resize import settled

SOURCE = """#set page(width: 360pt, height: 480pt, margin: 32pt)
#set heading(numbering: "1.")
= Warmth <first>

Compare @arch, #link(<arch>)[return] and @eq.

#link("https://example.org/heat?x=2#notes")[Study notes]

#link("notes.typ#L2")[Local notes]

#pagebreak()

= Arch <arch>

Here is an example document with equations.
#set math.equation(numbering: "(1)")
$ 1 + 1 = 2 $ <eq>

Back to @first.
"""
PROFILE = {"ltex": {"enabled": False}, "hover_delay_ms": 140, "floating_status_history": False}


def exercise(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with workspace("Warmth.typ", SOURCE, opts, profile=PROFILE, extra=("--ui-theme", "blood-dark"),
                   files={"notes.typ": "First line\nHeat and flux\n"}) as s:
        s.post("resize", 1386, 780)
        s.renderer(renderer)
        settled(s, 1)
        for detached in (False, True):
            if detached:
                s.trigger("preview.popout")
                settled(s, 1, True)
            surface = "detached" if detached else "docked"

            def send(*args):
                return s.post("preview-window", *args) if detached else s.post(*args)

            def controls():
                return send("controls")["controls"]

            def control(name):
                return next((c for c in controls() if c["name"] == "preview.link." + name), None)

            def position():
                g = send("geometry")
                return [g[k] for k in ("revision", "page", "zoom", "top", "left")]

            def move(c):
                send("hover", c["x"], c["y"])

            def shot(label):
                if opts.capture:
                    print("Capture", renderer, surface, label, send("snapshot")["path"], flush=True)

            geometry = send("geometry")
            original = position()
            paper = next(c for c in controls() if c["name"] == "preview")
            page = geometry["pages"][0]
            # The heading reference sits at (97,54) pt in this fixed
            # fixture. One pointer event must suffice even on a cold page.
            x = paper["x"] - paper["width"]/2 + page["x"] + 97*geometry["scale"]
            y = paper["y"] - paper["height"]/2 + page["y"] + 54*geometry["scale"]
            send("hover", x, y)
            send("hover", 2, 2)
            time.sleep(.21)
            assert not send("links")["visible"]
            send("hover", x, y)
            wait_for("one hover opens the second-page target", lambda: send("links")["ready"], 12)
            card = send("links")
            assert card["anchor"] == "arch" and card["page"] == 2 and card["viewport"]["width"] == 1, card
            assert position() == original
            wait_for("exact heading and count", lambda: (c := control("label")) and "arch" in c["hint"]
                     and "2 refs" in c["hint"])
            viewer = control("viewer")
            move(viewer)
            shot("label")
            send("wheel", 0, -31, viewer["x"], viewer["y"])
            assert 0 < send("links")["viewport"]["width"] < 1 and position() == original
            send("key", "escape")
            assert not send("links")["visible"] and position() == original
            move(control("url"))
            wait_for("literal address", lambda: send("links")["ready"] and control("address"))
            assert control("address")["hint"] == "https://example.org/heat?x=2#notes"
            shot("address")
            send("hover", x, y)
            wait_for("one move from address to label", lambda: send("links")["ready"] and control("label"))
            send("hover", 1, 1)
            assert not send("links")["visible"] and position() == original
            # Returning from outside and moving between two targets must
            # never require another pointer event over the chosen one.
            move(control("url"))
            send("hover", x, y)
            wait_for("latest reference only", lambda: send("links")["ready"] and control("label"))
            if detached:
                label = control("label")
                send("click", label["x"], label["y"])
                wait_for("heading opens its definition", lambda: s.selection() == [SOURCE.index("<arch>", SOURCE.index("= Arch")), 0])
                assert not send("links")["visible"]
                s.post("preview-window", "close")
            else:
                send("key", "escape")
            assert not s.path.with_suffix(".pdf").exists() and s.path.read_text() == s.source() == SOURCE
            print("PASS", renderer, surface, "label, refs, hover cancellation, URL, isolated zoom and unchanged source", flush=True)
