"""Exercise the actual refraction pass and compare glyphs in offscreen views."""
import argparse
import time

from document import configure, workspace
from effects import panel, choose, quiet, PREFIX, PROFILE
from window_alignment import pixels
from resize import settled

SOURCE = """= Refraction

A little boat makes its way across the river.
Reeds bow gently at the water's edge.
With each stroke, the sky ripples.
A current bends the silver light.
The reflections split and merge again.
A wave moves through the type.
Where the ducks swim, the ink follows.
When all is still the letters return.
"""
# These comparisons advance the effects clock manually. Keep the independent
# wall-clock caret steady so exact frame equality still tests every pixel.
FRAME_PROFILE = {**PROFILE, "english_grammar": False, "blink_caret": False}
OPTIONS = {**FRAME_PROFILE, "hover_delay_ms": 1500,
           "editor_effects": {"cursor_input": "Both", "cursor_afterburner": True, "cursor_trail": "Wake"}}


def step(s, ms):
    s.post("effects", "step", ms)


def shot(s, label):
    event = s.post("snapshot")
    print("Capture", label, event["path"], flush=True)
    return event


def pixels_moved(opts, before, after, final, table, style):
    still, width, _, scale = pixels(opts.binary, before)
    bent = pixels(opts.binary, after)[0]
    rest = pixels(opts.binary, final)[0]
    box, editor = table
    x = round((box["x"]-box["width"]/2)*scale)
    y = round((box["y"]-box["height"]/2)*scale)
    gutter = int(editor["gutter"]*scale)
    end = round((box["x"]+box["width"]/2)*scale)
    rows = set()
    gain = loss = 0
    for row in range(y+round(2*editor["lineHeight"]*scale), y+round(10*editor["lineHeight"]*scale)):
        start = row*width
        # Header, preview, gutter and controls are not part of the lens.
        assert still[(start+x)*4:(start+x+gutter)*4] == bent[(start+x)*4:(start+x+gutter)*4]
        assert still[(start+end)*4:(start+width)*4] == bent[(start+end)*4:(start+width)*4]
        region = slice(4*(start+x+gutter+4), 4*(start+end-18))
        assert still[region] == rest[region], (style, "residual distortion", row)
        # A coloured overlay alone cannot move strokes in both directions.
        for a, b in zip(still[region][1::4], bent[region][1::4]):
            if abs(a-b) > 96:
                gain += b > a
                loss += a > b
                rows.add(int((row-y)/(scale*editor["lineHeight"])))
    assert min(gain, loss) > 24 and len(rows) >= 2, (style, gain, loss, rows)
    print("PASS", style, "moved glyph pixels on", len(rows), "rows,", gain, "lighter,", loss,
          "darker, unchanged gutter and PDF, exact recovery", flush=True)


def run(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    theme = "forest-dark" if opts.interactive else "ocean-light"
    with workspace("Water.typ", SOURCE, opts, profile=OPTIONS, extra=("--ui-theme", theme)) as s:
        s.renderer(engine)
        s.post("resize", 1280, 606)
        pos = SOURCE.index("Where")
        s.select(pos)
        settled(s, 1)
        box, editor = s.controls()["source"], s.post("editor")
        left = round(box["x"]-box["width"]/2+editor["gutter"])
        top = round(box["y"]-box["height"]/2)
        y = top+round(editor["lineHeight"]*5.7)
        for style in ("Wake", "Ripple"):
            if style == "Ripple":
                panel(s)
                choose(s, "cursor_trail", style)
                s.button("settings.effects.trail")
                time.sleep(.18)
                demo = s.post("effects")
                assert demo["refracted_frames"] and demo["live_styles"] == {style: 1}, demo
                if opts.capture:
                    shot(s, "sample "+style)
                s.key("cmd+w")
                assert not s.post("effects")["live"]
            step(s, 0)
            s.post("hover", left+84, y)
            before = shot(s, style+" resting")
            for j in range(1, 12):
                s.post("hover", left+84+j*13, y+j)
                step(s, 24)
            for _ in range(3):
                step(s, 32)
            moving = shot(s, engine+" "+style)
            assert s.selection() == [pos, 0]
            state = s.post("effects")
            assert state["live_styles"] == {style: 1} and state["refracted_frames"] > 1
            assert state["active_count"] == 0 and not s.post("cues")["scheduled"]
            for _ in range(19):
                step(s, 50)
            quiet(s)
            final = shot(s, style+" recovered")
            pixels_moved(opts, before, moving, final, (box, editor), style)
            assert s.post("effects")["refracted_frames"] == 0
            s.key("right")
            step(s, 18)
            assert s.post("effects")["live_styles"] == {style: 1}
            s.post("effects", "run")
            s.key("left")
            assert s.post("effects")["live"]
            s.post("window", "deactivate")
            assert not s.post("effects")["live"]
            s.post("window", "activate")
            assert not s.post("effects")["live"]
        for origin in ("Pointer", "Caret", "Both"):
            panel(s)
            choose(s, "cursor_input", origin)
            s.key("cmd+w")
            step(s, 0)
            s.key("right")
            assert s.post("effects")["live"] == (origin != "Pointer"), origin
            s.post("effects", "run")
            step(s, 0)
            for j in range(4):
                s.post("hover", left+200-j*10, y)
                step(s, 16)
            assert s.post("effects")["live"] == (origin != "Caret"), origin
            s.post("effects", "run")
            s.key("left")
        panel(s)
        s.button(PREFIX+"enabled")
        s.key("cmd+w")
        for j in range(5):
            s.post("hover", left+80+j*11, y)
        s.key("right")
        assert not s.post("effects")["live"]
        assert s.source() == s.path.read_text() == SOURCE
        print("PASS", engine, "caret, pointer, both, isolated sample, blur, master toggle, no source changes")


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
