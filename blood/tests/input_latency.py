"""Check the first edited frame and record independent input and render timings."""
import argparse
import hashlib
import json
import platform
import subprocess
import time

from document import configure, EVIDENCE, workspace
from effects import PROFILE, panel, choose
from effects_pacing import distribution, effects_pacing_fixture
from resize import settled
from water import SOURCE, step, shot
from window_alignment import pixels


def exercise(opts, renderer, mode):
    source = effects_pacing_fixture(typst=True)
    profile = {**PROFILE, "english_grammar": False, "editor_effects": {
        "enabled": mode != "Off", "cursor_afterburner": mode == "Wake", "cursor_trail": "Wake"}}
    elapsed = []
    with workspace("Latency.typ", source, opts, profile=profile) as s:
        s.renderer(renderer)
        s.post("resize", 1512, 877)
        settled(s, 1)
        pos = source.index("amplitude", source.index("Row 0006:"))+4
        s.select(pos)
        time.sleep(.55)
        assert not s.post("latency")["frames"]
        # The demo and a fresh selection of Wake must never enable the mouse.
        assert s.post("effects")["options"]["cursor_input"] == "Caret"
        for x in range(380, 496, 16):
            s.post("window", "move", "editor", x, 165)
        assert not s.post("effects")["live"]
        s.post("latency", "begin")
        for _ in range(30):
            for event in (("commit", "x"), ("window", "key", "editor", "backspace")):
                t = time.perf_counter_ns()
                s.post(*event)
                # The second reply cannot overtake the dirty scene.
                s.post("effects")
                elapsed.append((time.perf_counter_ns()-t)//1000)
                time.sleep(.034)
        frames = s.post("latency")["frames"]
        assert len(frames) == 60, len(frames)
        for sample in frames:
            assert sample["ink"] == sample["retained"] and sample["deferred"] == (mode != "Off"), sample
            parts = sum(sample[name] for name in ("model_us", "paint_us", "submit_us"))
            assert 0 <= sample["first_us"]-parts <= 2 and sample["first_us"] > 0, sample
        s.post("latency", "end")
        assert not s.post("latency")["frames"]
        after = s.post("effects")["counts"]
        assert after["burst_count"] == (0 if mode == "Off" else 60), after
        if mode != "Off":
            assert after["reused"] > 0
        assert s.source() == s.path.read_text() == source and s.selection() == [pos, 0]
    for i, action in enumerate(("typing", "delete")):
        print("PASS", renderer, mode, action, "input to first offscreen frame",
              distribution([sample["first_us"] for sample in frames[i::2]]),
              "CLI", distribution(elapsed[i::2]), flush=True)
    return {"frames": frames, "round_trip_us": elapsed}


def changed(opts, s, clean, first, last, label, age=0):
    submitted = pixels(opts.binary, clean)[0]
    a, w, h, scale = pixels(opts.binary, first)
    b, w2, h2, _ = pixels(opts.binary, last)
    assert (w, h) == (w2, h2)
    box = s.controls()["source"]
    top = int((box["y"]-box["height"]/2)*scale)
    left = int((box["x"]-box["width"]/2+s.post("editor")["gutter"]+3)*scale)
    end = int((box["x"]+box["width"]/2-16)*scale)
    xs, rows = set(), set()
    for y in range(top+int(50*scale), top+int(214*scale)):
        lo, hi = 4*(y*w+left), 4*(y*w+end)
        assert submitted[lo:hi] == b[lo:hi], (label, "effect on first text frame", y)
        if a[lo:hi] == b[lo:hi]:
            continue
        for x in range(lo, hi, 4):
            if max(abs(a[x+j]-b[x+j]) for j in range(3)) > 35:
                xs.add((x-lo)//4)
                rows.add(y)
    assert len(xs) > 12*scale and len(rows) > 6*scale, (label, len(xs), len(rows))
    print("PASS", label, f"clean text first, visible on effect frame at {age} ms", len(xs), "columns", len(rows), "rows", flush=True)


def first_frame(opts, renderer):
    theme = "blood-dark" if opts.interactive else "blood-light"
    with workspace("First.typ", SOURCE, opts, profile={**PROFILE, "english_grammar": False},
                   extra=("--ui-theme", theme)) as s:
        s.renderer(renderer)
        pos = SOURCE.index("reflections")+3
        s.select(pos)
        settled(s, 1)
        for pair in (("Twinkle", "Gather"), ("Splash", "Surge")):
            if pair[0] == "Splash":
                panel(s)
                choose(s, "typing.particles", pair[0])
                choose(s, "delete.particles", pair[1])
                s.key("cmd+w")
            assert not s.post("effects")["options"]["cursor_afterburner"]
            for name, event in zip(pair, (("commit", "x"), ("window", "key", "editor", "backspace"))):
                step(s, 0)
                s.post(*event)
                clean = shot(s, name+" first text frame")
                step(s, 0)
                first = shot(s, name+" onset")
                assert set(s.post("effects")["live_styles"]) == {name}
                s.post("effects", "run")
                last = shot(s, name+" settled")
                changed(opts, s, clean, first, last, name)
            assert s.source() == SOURCE and s.selection() == [pos, 0]


def active_input(opts, renderer):
    # Start with a displaced source and a live texture. Every intervening
    # caret and input edit must keep the previous animation until a tick.
    heavy = {"particles": "Supernova", "shake": True, "glow": True, "flash": True}
    fx = {"cursor_afterburner": True, "cursor_trail": "Wake", "density": "High",
          "actions": {"typing": heavy, "delete": heavy}}
    with workspace("Overlap.typ", SOURCE, opts, profile={**PROFILE, "english_grammar": False,
                   "editor_effects": fx}) as s:
        s.renderer(renderer)
        pos = SOURCE.index("reflections")+3
        s.select(pos)
        settled(s, 1)
        step(s, 0)
        s.post("latency", "begin")
        for event in (("commit", "x"), ("window", "key", "editor", "left"),
                      ("window", "key", "editor", "right"), ("window", "key", "editor", "backspace")):
            s.post(*event)
            if event[-1] == "backspace":
                held = shot(s, "new deletion during Shake and Wake")
            step(s, 12)
            step(s, 16)
            state = s.post("effects")
            assert state["feedback"] and "Supernova" in state["live_styles"], state
            assert state["refracted_frames"] > 0, state
        moving = shot(s, "next animation after overlapping input")
        assert s.selection() == [pos, 0] and s.source() == SOURCE
        frames = s.post("latency")["frames"]
        assert len(frames) == 4 and all(f["deferred"] and f["ink"] == f["retained"] for f in frames), frames
        assert not frames[0]["retained"] and all(f["retained"] for f in frames[1:]), frames
        s.post("effects", "run")
        rest = shot(s, "after overlapping input settles")
        held_ink, new_ink, base = editor_regions(opts, s, (held, moving, rest))
        assert held_ink != new_ink and base not in (held_ink, new_ink)
        print("PASS overlapping typing, deletion and caret motion reuse the prior effect layer", flush=True)


def editor_regions(opts, s, shots):
    box = s.controls()["source"]
    gutter = s.post("editor")["gutter"]
    def region(event):
        data, width, _, scale = pixels(opts.binary, event)
        top = int((box["y"]-box["height"]/2)*scale)
        left = int((box["x"]-box["width"]/2+gutter+3)*scale)
        right = int((box["x"]+box["width"]/2-16)*scale)
        return b"".join(data[(y*width+left)*4:(y*width+right)*4]
                        for y in range(top+int(48*scale), top+int(215*scale)))
    return [region(event) for event in shots]


def arrows(opts, renderer):
    for trail in ("Wake", "Braid"):
        fx = {"cursor_input": "Caret", "cursor_afterburner": True, "cursor_trail": trail}
        with workspace("Glide.typ", SOURCE, opts, profile={**PROFILE, "english_grammar": False,
                       "editor_effects": fx}, extra=("--ui-theme", "blood-dark")) as s:
            s.renderer(renderer)
            s.post("resize", 1180, 664)
            x = SOURCE.index("reflections")
            s.select(x)
            settled(s, 1)
            step(s, 0)
            s.post("window", "repeat", "editor", "right", 4)
            for _ in range(4):
                step(s, 18)
            live = shot(s, trail+" active")
            painted = s.post("effects")["counts"]["frames"]
            s.post("latency", "begin")
            s.post("window", "repeat", "editor", "right")
            assert s.selection() == [x+5, 0]
            key = shot(s, trail+" repeated right")
            s.post("window", "repeat", "editor", "left")
            assert s.selection() == [x+4, 0]
            back = shot(s, trail+" repeated left")
            assert painted == s.post("effects")["counts"]["frames"]
            frames = s.post("latency")["frames"]
            assert len(frames) == 2 and all(f["retained"] and f["deferred"] for f in frames)
            step(s, 18)
            resumed = shot(s, trail+" resumed")
            s.post("effects", "run")
            off = shot(s, trail+" settled")
            s.post("window", "repeat", "editor", "right")
            right = shot(s, trail+" right without effect")
            a, b, c, d, e, f = editor_regions(opts, s, (live, key, back, resumed, off, right))
            assert a == c and b != c and d != c and e not in (a, d)
            changed_pixels = sum(abs(x-y) > 12 for x, y in zip(b[::4], f[::4]))
            assert changed_pixels > 75, (trail, changed_pixels)
            assert s.source() == SOURCE
            print("PASS", renderer, trail, "two key repeats retain identical animation at identical caret,",
                  changed_pixels, "effect pixels at advanced caret and visible next tick", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    renderer = "Tinymist" if opts.interactive else "PDFium"
    values = {"renderer": renderer, "binary": hashlib.sha256(opts.binary.read_bytes()).hexdigest(),
              "macOS": platform.mac_ver()[0], "cpu": subprocess.check_output(
                  ["/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip(),
              "scope": "From private-window input dispatch through offscreen submission. Excludes physical presentation."}
    for mode in ("Off", "Default", "Wake"):
        values[mode] = exercise(opts, renderer, mode)
        (EVIDENCE / f"input-latency-{renderer}.json").write_text(json.dumps(values, indent=2)+"\n")
    if opts.capture:
        first_frame(opts, renderer)
        active_input(opts, renderer)
        arrows(opts, renderer)
