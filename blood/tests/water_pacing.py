"""Matched offscreen input and idle-frame runs on the saved 2,000-row fixture."""
import argparse
import hashlib
import json
import platform
import subprocess
import time

from document import configure, EVIDENCE, workspace
from effects_pacing import distribution, effects_pacing_fixture
from resize import settled
from water import OPTIONS


def bench(opts, renderer, mode):
    source = effects_pacing_fixture(typst=True)
    prefs = {**OPTIONS, "editor_effects": {"enabled": True, "cursor_afterburner": mode != "Off",
             "cursor_trail": "Jet" if mode == "Off" else mode, "cursor_input": "Caret"}}
    key_us = []
    intervals = []
    with workspace("WakePacing.typ", source, opts, profile=prefs, extra=("--ui-theme", "forest-dark")) as s:
        s.renderer(renderer)
        s.post("resize", 1280, 720)
        settled(s, 1)
        start = source.index("amplitude", source.index("Row 0006:"))+4
        s.select(start)
        time.sleep(.8)
        for repeat in range(4):
            submitted = []
            for direction in ("right", "left"):
                for _ in range(18):
                    t = time.perf_counter_ns()
                    s.key(direction)
                    submitted.append((time.perf_counter_ns()-t)//1000)
                    time.sleep(.018)
            live = s.post("effects")
            if mode in ("Wake", "Ripple"):
                assert live["refracted_frames"] > 0, live
            assert live["live"] == (mode != "Off")
            # Measure a full tail without observer round trips or PNG encoding.
            s.key("right")
            time.sleep(1.05)
            state = s.post("effects")
            samples = state["counts"]["intervals_us"][len(live["counts"]["intervals_us"])+1:]
            assert not state["live"] and not s.post("cues")["scheduled"]
            if mode in ("Wake", "Ripple"):
                reused = state["counts"]["reused"] - live["counts"]["reused"]
                assert reused > 8 and reused >= .7*len(samples), (reused, len(samples))
            if mode != "Off":
                assert samples and all(d > 0 for d in samples)
            if repeat > 0:
                key_us.extend(submitted)
                intervals.extend(samples)
            s.select(start)
        assert s.source() == s.path.read_text() == source
    print("PASS", renderer, mode, "input", distribution(key_us),
          "tail", distribution(intervals) if intervals else "idle", flush=True)
    return {"key_us": key_us, "intervals_us": intervals}


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    renderer = "Tinymist" if opts.interactive else "PDFium"
    report = {"renderer": renderer, "binary": hashlib.sha256(opts.binary.read_bytes()).hexdigest(),
              "macOS": platform.mac_ver()[0], "cpu": subprocess.check_output(
                  ["/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip(),
              "scope": "Private Blood CLI key round trips and frame preparation intervals, not display scanout."}
    for mode in ("Off", "Ribbon", "Wake", "Ripple"):
        report[mode] = bench(opts, renderer, mode)
        (EVIDENCE / f"water-pacing-{renderer}.json").write_text(json.dumps(report, indent=2)+"\n")
