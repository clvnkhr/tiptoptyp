"""Check the actual grid and the motion inside every Settings sample."""
import argparse
import hashlib

from document import configure, workspace
from effects import PROFILE, PREFIX, choose, panel
from water import SOURCE, step
from window_alignment import pixels


BURSTS = """Twinkle Gather Orbit Confetti Explosion Shotgun Flamethrower Railgun Plasma
Bloom Prism Helix Fireworks Dandelion Spiral Supernova Pinwheel Pixelate Hearts
Aurora Chimes Meteors Bubbles Snowflake Satellites Splash Surge""".split()
TAILS = "Smoke Embers Fireflies Petals Snow Halo".split()
TRAILS = "Jet Ribbon Stardust Wake Ripple Eddy Drizzle Comet Cinders Braid Morse Neon".split()
LENSES = {"Wake", "Ripple", "Eddy", "Drizzle", "Splash", "Surge"}


def tile(opts, s, label, area, record=True):
    event = s.post("snapshot")
    data, w, h, scale = pixels(opts.binary, event)
    x = round((area["x"]-area["width"]/2)*scale)
    y = round((area["y"]-area["height"]/2)*scale)
    # Ignore the sample title, the active caret and the outline. Both
    # frames have the same theme, selected item and text.
    middle = x+round(area["width"]*scale/2)
    x0, x1 = middle-round(124*scale), middle+round(124*scale)
    y0, y1 = y+round(3*scale), y+round((area["height"]-3)*scale)
    assert 0 <= x0 < x1 <= w and 0 <= y0 < y1 <= h
    if record:
        print("Capture", label, event["path"], flush=True)
    # The trail sweeps from -80 to 80 pt in 460 ms. Exclude its two
    # caret positions so cursor motion alone cannot pass the test.
    gaps = [middle+round((-80+160*t/460)*scale) for t in (204, 247)]
    if label not in TRAILS:
        return b"".join(data[4*(row*w+x0):4*(row*w+x1)] for row in range(y0, y1))
    margin = round(3*scale)
    spans = [(x0, gaps[0]-margin), (gaps[0]+margin, gaps[1]-margin), (gaps[1]+margin, x1)]
    return b"".join(data[4*(row*w+a):4*(row*w+b)] for row in range(y0,y1) for a,b in spans)


def grid(opts, s, key, choices):
    s.button(PREFIX+key)
    items = s.controls()
    names = [name[10:] for name in items if name.startswith("menu.item.")]
    assert set(names) == set(choices), (key, names)
    info = s.post("menu")["menu"]
    assert not info["query"] and info["first"] == 0
    x, y, w, h = info["bounds"]
    assert x >= 8 and y >= 36 and x+w <= 722 and y+h <= 552
    points = [items["menu.item."+name] for name in choices]
    assert len(set((p["x"], p["y"]) for p in points)) == len(points)
    assert all(x <= p["x"] < x+w and y <= p["y"] < y+h for p in points)
    if opts.capture:
        s.snapshot(key+" picker")
    if key == "typing.particles":
        s.key("right")
        assert s.post("menu")["menu"]["selected"] == "Gather"
        s.key("down")
        assert s.post("menu")["menu"]["selected"] == "Shotgun"
        s.key("up")
        s.key("left")
        assert s.post("menu")["menu"]["selected"] == "Twinkle"
        s.post("text", "surge")
        assert s.post("menu")["menu"]["selected"] == "Surge"
        s.key("left")
        assert s.post("menu")["menu"]["query"] == "surge"
    s.key("escape")
    assert s.post("menu")["menu"] is None


def run(opts):
    theme = "blood-dark" if opts.interactive else "blood-light"
    recorded = set()
    assert len(set(BURSTS+TAILS+TRAILS)) == len(BURSTS)+len(TAILS)+len(TRAILS) == 45
    with workspace("Effects.typ", SOURCE, opts, profile=PROFILE, extra=("--ui-theme", theme)) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        assert s.post("effects")["options"]["cursor_input"] == "Caret"
        panel(s)
        step(s, 0)
        for key, names in (("typing.particles", BURSTS), ("typing.lingering", TAILS), ("cursor_trail", TRAILS)):
            trail = key == "cursor_trail"
            grid(opts, s, key, names if trail else ["Off", *names])
            for name in names:
                before = s.post("effects")["options"]
                choose(s, key, name)
                # Reselecting the current style uses its explicit play key.
                if s.post("effects")["options"] == before:
                    s.button("settings.effects.trail" if trail else "settings.effects.try.typing")
                for _ in range(6 if trail else 4):
                    step(s, 34)
                demo = s.post("effects")
                assert set(demo["live_styles"]) == {name}, (name, demo)
                assert 0 <= demo["active_count"] <= 256
                if name in LENSES:
                    assert demo["refracted_frames"] > 0, name
                if opts.capture:
                    area = s.controls()["settings.effects.preview"]
                    a = tile(opts, s, name, area)
                    step(s, 43)
                    b = tile(opts, s, name, area, False)
                    delta = sum(abs(u-v) > 6 for u, v in zip(a, b))
                    assert delta > 12, (name, delta)
                    signature = hashlib.sha256(a).digest()
                    assert signature not in recorded, name
                    recorded.add(signature)
            print("PASS", theme, len(names), key, "settings previews and grid selection", flush=True)
            if not trail:
                choose(s, key, "Off")
        s.key("cmd+w")
        assert not s.post("effects")["live"] and s.source() == SOURCE
        assert not s.post("effects")["options"]["cursor_afterburner"]
        assert not opts.capture or len(recorded) == 45


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
