"""Check Metal ink against the Mac traffic lights without ordering a window in."""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import struct
import subprocess
from document import configure, workspace, wait_for, ROOT, EVIDENCE

PROFILE = {"interface_theme": "Light", "light_theme": {"source": "builtin", "value": "ocean-light"},
           "dark_theme": {"source": "builtin", "value": "forest-dark"}, "floating_status_history": False,
           "ltex": {"enabled": False}}
SOURCE = (ROOT / "docs/ui-snapshots/theme-fixture.typ").read_text()


def pixels(binary, event):
    image = Path(event["path"]).read_bytes()
    w, h = struct.unpack(">II", image[16:24])
    scale = event["frame"]["scale"]
    assert [w, h] == [n * scale for n in event["frame"]["size"]]
    rgba = subprocess.check_output([binary, "--image-worker", str(w), str(h)], input=image, timeout=15)
    assert len(rgba) == w*h*4
    return rgba, w, h, scale


def measure(binary, event, actual, controls, heading):
    label = event["label"]
    assert actual["fits"] and not actual["visible"] and actual["conflicts"] == 0, actual
    frame = event["frame"]
    assert actual["alpha"] == int(not frame["transparent"])
    assert math.isclose(actual["glass"], frame["backdrop"]["glass"], abs_tol=.001)
    b = frame["backdrop"]
    assert actual["whiteLevel"] == (b["white_level_percent"] or 0)
    assert not actual["tintedFrost"] and actual["blurRadius"] == round(b["frost"]*50), actual
    assert not (b["glass"] and b["frost"])
    assert actual["mask"] == (b["effect_from"] != b["effect_to"])
    centers = [r[1] for r in actual["centersAndSizes"]]
    assert frame["fullscreen"] == actual["simulatedFullscreen"]
    if frame["fullscreen"]:
        assert not centers and not frame["transparent"] and actual["titleHeight"] == 0
        target = 16
    else:
        assert len(centers) == 3 and max(centers) == min(centers)
        target = centers[0]
    data, w, h, scale = pixels(binary, event)
    if "background" in event:
        expected = bytes.fromhex(event["background"].removeprefix("#")) + bytes([204])
        for x in (2, w//2, w-3):
            rgba = data[4*x:4*x+4]
            assert max(abs(a-b) for a, b in zip(rgba, expected)) <= 2, (label, x, rgba.hex(), expected.hex())
        actual["background"] = data[:4].hex()
        # The window supplies all of the tint to both surfaces.
        # Check the actual A4 margin, along with editor pixels on the same row.
        panes = {c["name"]: c for c in controls if c["name"] in ("preview", "source")}
        preview, editor = panes["preview"], panes["source"]
        page = event["paperBounds"]
        x = preview["x"] - preview["width"]/2 + page["x"] + .95*page["w"]
        top = preview["y"] - preview["height"]/2 + page["y"]
        y = h//2
        assert top < y/scale < top+page["h"] and 0 < x*scale < w
        i = 4*(y*w+round(x*scale))
        sample = data[i:i+4]
        left = round((editor["x"]-.3*editor["width"])*scale)
        right = round((editor["x"]+.3*editor["width"])*scale)
        row = Counter(data[j:j+4] for j in range(4*(y*w+left), 4*(y*w+right), 4))
        source = row.most_common(1)[0][0]
        actual["page"] = sample.hex()
        actual["editor"] = source.hex()
        assert sample == source and max(abs(a-b) for a, b in zip(sample, expected)) <= 2, (
            label, "Comfy", sample.hex(), source.hex(), expected.hex())
    dark = frame["backdrop"]["dark"]
    results = {}

    def ink(name, left, right):
        rows = []
        # These primary controls have white glyphs on solid red in both
        # appearances. Count the actual fill and glyphs independently.
        primary = frame["palette"] in ("blood-light", "blood-dark") and name in (
            "tabs.pin", "build.compile", "build.options")
        # Saturated red can have a low luma even at full opacity.
        logo = bytes.fromhex(event["logo"][1:]) if name == "window.color" and "logo" in event else None
        red = 0
        for y in range(scale, int(2*target*scale) - scale):
            start = len(rows)
            for x in range(round(left*scale), round(right*scale)):
                i = 4*(y*w+x)
                r, g, b, a = data[i:i+4]
                level = .213*r + .715*g + .072*b
                # Transparent captures carry straight RGB. Low-alpha text-
                # colored fills are paint, not full-strength glyph ink.
                level = (level*a + (0 if dark else 255)*(255-a))/255
                if primary:
                    if a == 255 and abs(r-220) <= 1 and abs(g-31) <= 1 and abs(b-58) <= 1:
                        red += 1
                    if a == 255 and min(r, g, b) >= 175:
                        rows.append(y)
                elif logo:
                    if a >= 245 and max(abs(x-y) for x, y in zip((r, g, b), logo)) <= 32:
                        rows.append(y)
                elif a and (level > 125 if dark else level < 157):
                    rows.append(y)
            # The active tab has a continuous accent rule under all its
            # cells. Exclude only solid rows when measuring glyphs.
            if name.startswith("tabs.") and len(rows)-start == round(right*scale)-round(left*scale):
                del rows[start:]
        if primary:
            assert red >= 80*scale**2, (label, name, "missing primary red", red, event["path"])
        assert len(rows) >= 10, (label, name, "no visible ink", event["path"])
        center = (min(rows) + max(rows) + 1) / (2*scale)
        # Descenders on g, y, etc. can extend below the shared cap baseline.
        assert abs(center-target) <= 1.5, (label, name, center, target, event["path"])
        results[name] = center

    for c in controls:
        if c["y"] >= 2*target:
            continue
        assert abs(c["y"]-target) <= .5, (label, c, target)
        half = c["width"]/2-1
        ink(c["name"], c["x"]-half, c["x"]+half)
    if heading:
        x = w/(2*scale)
        ink("title", x-min(112, x-84), x+min(112, x-84))
    assert results, label
    if "window.color" in results:
        assert abs(results["window.color"]-target) <= .75
        assert {"tabs.select", "edit.find", "application.settings"} <= results.keys()
    if heading == "settings":
        assert {"settings.json", "settings.help"} <= results.keys()
    # At the top edge of the editor there is no inset/sidebar material.
    if label in ("main", "compact", "wide-dark", "solid", "clear", "fade", "fullscreen"):
        for x in (2, w//2, w-3):
            backdrop = frame["backdrop"]
            t = x/w
            expected = round(255*((1-t)*backdrop["start"]+t*backdrop["end"]))
            assert abs(data[4*x+3]-expected) <= 2, (label, x, data[4*x+3], expected)
    return results


def frame_check(opts, group, name="alignment"):
    stream = "".join(json.dumps(event)+"\n" for event, _, _ in group)
    tool = ROOT / "blood/out/window-frame"
    output = subprocess.check_output([tool, "--chart"], input=stream, text=True, timeout=50)
    proof = [json.loads(line) for line in output.splitlines()]
    assert len(group) == len(proof)
    for (event, controls, heading), actual in zip(group, proof):
        assert actual["raw"] == event["path"]
        actual["label"] = event["label"]
        actual["inkCenters"] = measure(opts.binary, event, actual, controls, heading)
        if opts.capture:
            print("Capture", event["label"], actual["path"], flush=True)
    tag = "tinymist" if opts.interactive else "pdfium"
    (EVIDENCE / f"{name}-{tag}.json").write_text(json.dumps(proof, indent=2)+"\n")
    print("PASS", len(proof), "windows,", sum(len(r["inkCenters"]) for r in proof),
          "visible labels and icons, native backing transitions, and viewport alpha", flush=True)


def slider(s, value):
    c = next(c for c in s.post("controls")["controls"]
             if c["name"] == "settings.slider" and c["hint"] == "Background opacity")
    x = c["x"] + (value/100-.5)*(c["width"]-14)
    s.post("pointer", "down", c["x"], c["y"])
    s.post("pointer", "move", x, c["y"])
    s.post("pointer", "up", x, c["y"])
    b = s.post("frame")["frame"]["backdrop"]
    assert round(b["start"]*100) == value, b


def check(opts):
    frames = []
    with workspace("Alignment.typ", SOURCE, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")

        def snap(label, heading="", preview=False):
            prefix = ("preview-window",) if preview else ()
            controls = s.post(*prefix, "controls")["controls"]
            event = s.post(*prefix, "snapshot")
            f = event["frame"]
            assert f["conflicts"] == 0 and not f["unifiedToolbar"], f
            assert f["backdrop"]["dark"] == (f["palette"] == "forest-dark"), f
            frames.append((dict(event, label=label), controls, heading))
            return f

        def mode(dark):
            f = s.post("frame")["frame"]
            return f["palette"] == ("forest-dark" if dark else "ocean-light") and f["backdrop"]["dark"] == dark

        assert snap("main")["palette"] == "ocean-light"
        s.key("cmd+,")
        snap("settings", "settings")
        # A release on a different segment must not change the interface.
        buttons = {c["hint"]: c for c in s.post("controls")["controls"]}
        for kind, name in [("down", "Dark"), ("up", "Light")]:
            s.post("pointer", kind, buttons[name]["x"], buttons[name]["y"])
        assert mode(False)
        for name in ("Dark", "Light"):
            c = buttons[name]
            s.post("click", c["x"], c["y"])
            wait_for(name, lambda: mode(name == "Dark"))
        assert s.post("frame")["frame"]["materials"] == 1
        s.button("Dark theme")
        assert s.menu_open("Dark theme")
        snap("picker", "settings")
        s.post("text", "Forest Dark")
        s.key("enter")
        wait_for("selected palette also changes the interface", lambda: mode(True))
        assert snap("dark", "settings")["backdrop"]["glass"] > 0
        for kind, channel in (("Glass", "glass"), ("Soft blur", "frost")):
            s.button(kind)
            for fade in ("Right", "Left", "Up", "Down", "Uniform"):
                s.button("Effect fades toward")
                s.button(fade)
                b = snap(channel + "-" + fade.lower(), "settings")["backdrop"]
                assert b[channel] > 0 and b["start"] == b["end"] == .8
                assert b["effect_vertical"] == (fade in ("Up", "Down"))
                assert (b["effect_from"] == 0) == (fade in ("Left", "Up"))
                assert (b["effect_to"] == 0) == (fade in ("Right", "Down"))
        # A change in tint must keep the same active blur.
        for opacity in (0, 10, 80):
            slider(s, opacity)
            current = snap(f"soft-{opacity}", "settings")
            assert current["backdrop"]["frost"] == b["frost"] > 0
        s.button("Reduce HDR highlights")
        wait_for("SDR mode", lambda: s.post("frame")["frame"]["backdrop"]["white_level_percent"] == 80)
        for name in ("Soft blur", "Glass", "Off", "Soft blur"):
            s.button(name)
            current = snap("range-" + name.lower().replace(" ", "-"), "settings")
            assert current["backdrop"]["white_level_percent"] == (None if name == "Off" else 80)
        s.button("Reduce HDR highlights")
        wait_for("automatic range", lambda: s.post("frame")["frame"]["backdrop"]["white_level_percent"] is None)
        s.post("resize", 360, 458)
        snap("narrow", "settings")
        s.button("settings.group")
        s.button("Editor")
        assert "settings.group" in s.controls()
        s.button("settings.group")
        s.button("Appearance")
        s.post("resize", 730, 560)
        s.button("Off")
        disabled = s.post("frame")["frame"]["backdrop"]
        assert disabled["glass"] == disabled["frost"] == 0 and disabled["start"] == .8
        s.button("Translucent background")
        s.key("cmd+w")
        assert not snap("solid")["transparent"]
        s.key("cmd+,")
        s.button("Translucent background")
        slider(s, 0)
        s.key("cmd+w")
        assert snap("clear")["backdrop"]["glass"] == 0
        s.key("cmd+,")
        slider(s, 43)
        s.button("Transparency fades toward")
        s.button("Left")
        s.key("cmd+w")
        assert snap("fade")["backdrop"]["start"] == 1
        s.key("cmd+,")
        s.button("Transparency fades toward")
        s.button("Uniform")
        slider(s, 80)
        s.button("Glass")
        s.key("cmd+w")
        normal = snap("wide-dark")
        assert normal["backdrop"]["glass"] > 0
        for _ in range(2):
            s.key("cmd+f")
            s.post("text", "h")
            s.key("escape")
            assert s.post("frame")["frame"]["materials"] == normal["materials"]
        for i in range(2):
            s.trigger("window.toggle_fullscreen")
            full = snap("fullscreen") if not i else s.post("frame")["frame"]
            assert full["fullscreen"] and full["materials"] == normal["materials"] + 1
            assert not full["transparent"] and not full["backdrop"]["glass"]
            assert s.controls()["window.color"]["x"] < 35
            s.key("cmd+ctrl+f")
            after = s.post("frame")["frame"]
            assert after["materials"] == full["materials"] + 1 and not after["fullscreen"], after
            assert after["backdrop"] == normal["backdrop"]
            assert s.controls()["window.color"]["x"] >= 85
            normal = after
        s.trigger("preview.popout")
        snap("detached", preview=True)
        s.post("preview-window", "close")
        s.trigger("edit.new_table")
        snap("table", "table")
        s.button("table.cancel")
        s.key("cmd+shift+p")
        assert s.menu_open("Commands")
        snap("commands")
        s.key("escape")
        s.post("resize", 740, 580)
        snap("compact")
        s.post("resize", 640, 400)
        snap("minimum")
        saved = json.loads(json.loads((s.path.parent / "prefs/app.ron").read_text())["tiptoptyp.settings.v1"])
        assert saved["interface_theme"] == "Dark" and saved["dark_theme"]["value"] == "forest-dark"
        assert saved["window_background"]["opacity_percent"] == 80
        assert s.path.read_text() == s.source() == SOURCE
    frame_check(opts, frames)
    with workspace("Reopen.typ", SOURCE, opts, profile=saved) as fresh:
        f = fresh.post("frame")["frame"]
        assert f["palette"] == "forest-dark" and f["backdrop"]["dark"] and f["transparent"]
        assert round(f["backdrop"]["start"]*100) == 80 and f["backdrop"]["glass"] > 0
    print("PASS saved appearance in a fresh process", flush=True)


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
