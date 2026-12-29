"""Measure the Blood render loop for the existing saved-document pacing workload."""
import argparse
import hashlib
import json
import math
import statistics
import sys
import time
from document import ROOT, EVIDENCE, configure, workspace

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_effects_journeys import effects_pacing_fixture


def distribution(samples):
    v = sorted(samples)
    return {"n": len(v), "median_ms": round(statistics.median(v)/1000, 3),
            "p95_ms": v[math.ceil(len(v)*.95)-1]/1000, "max_ms": max(v)/1000}


def exercise(opts, ext):
    profile = {"ltex": {"enabled": False}, "floating_status_history": False, "auto_save": False,
               # Keep the established 24/12-particle workload across default changes.
               "editor_effects": {"enabled": True, "density": "Low",
                                  "actions": {"typing": {"particles": "Explosion"}, "copy": {"particles": "Explosion"}}}}
    source = effects_pacing_fixture(typst=ext == "typ")
    events = []
    with workspace("pacing." + ext, source, opts, profile=profile) as s:
        if ext == "typ":
            s.renderer("Tinymist")
        expected = source
        s.select(len(source))
        assert s.selection() == [len(source), 0]
        time.sleep(1)
        for action in ("Typing", "Copy"):
            if action == "Copy":
                s.key("shift+left")
                assert s.selection() == [len(expected)-1, 1]
            for i in range(7):
                before = s.post("effects")["counts"]
                start = time.monotonic()
                if action == "Typing":
                    expected += "x"
                    s.post("text", "x")
                else:
                    s.key("cmd+c")
                submitted = time.monotonic()
                # Deliberately issue no requests while the finite burst is active.
                time.sleep(.9)
                after = s.post("effects")
                done = time.monotonic()
                counts = after["counts"]
                assert not after["live"] and not after["active_count"], after
                assert counts["burst_count"] == before["burst_count"] + 1 and counts["last_action"] == action, counts
                assert counts["emitted_count"] - before["emitted_count"] == (24 if action == "Typing" else 12)
                assert counts["marks"] > before["marks"] and counts["peak"] <= 24
                samples = counts["intervals_us"]
                assert len(samples) == counts["frames"]-before["frames"]-1 and 0 < len(samples) <= 256
                assert all(d > 0 for d in samples) and sum(samples) <= 640000
                assert s.source() == expected and s.post("state")["pane"] == "source"
                if action == "Copy":
                    assert s.post("clipboard")["clipboard"] == "x"
                events.append(dict(action=action, repetition=i, producer_ms=round((submitted-start)*1000, 3),
                                   elapsed_ms=round((done-submitted)*1000, 3), intervals_us=samples))
            current = events[-7:]
            print(ext, action, "first", distribution(current[0]["intervals_us"]), "warm",
                  distribution([d for r in current[1:] for d in r["intervals_us"]]), flush=True)
        assert s.path.read_text() == source
        s.restore()
    return events


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    if not opts.interactive:
        raise SystemExit("Use --interactive for the live Typst case")
    report = {"binary": hashlib.sha256(opts.binary.read_bytes()).hexdigest(),
              "scope": "Offscreen Blood effect frame preparation, excluding GPU execution and presentation",
              "warm_per_action": 6, "quiet_ms": 900}
    for ext in ("txt", "typ"):
        report[ext] = exercise(opts, ext)
        (EVIDENCE / "effects-pacing.json").write_text(json.dumps(report, indent=2)+"\n")
    print("PASS 28 finite bursts in 2,000-row saved documents", flush=True)
