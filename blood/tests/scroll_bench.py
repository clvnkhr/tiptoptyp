"""Matched, cursor-free scroll probe. Times include the CLI and rendering."""

import argparse
from pathlib import Path
from statistics import median, quantiles
from time import perf_counter_ns

from document import configure, workspace


def exercise(opts):
    profile = {
        "auto_save": False,
        "ltex": {"enabled": False},
        "english_grammar": False,
        "floating_status_history": False,
    }
    files = {f"part-{i:03}.typ": "Section" for i in range(140)}
    with workspace(
        "Scroll.typ",
        "= Heading\n" + "Lorem ipsum dolor sit amet.\n" * 600,
        opts,
        files,
        profile,
        extra=("--ui-theme", "blood-dark"),
    ) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("resize", 1280, 820)
        if opts.burst:
            return pulse_samples(s)
        s.key("cmd+2")
        source = s.controls()["source"]
        rail = next(c for c in s.post("controls")["controls"] if c["name"] == "explore")
        results = {}
        for name, area in (("editor", source), ("files", rail)):
            times = []
            # Exact row multiples make the distances match the pre-upgrade build.
            for step in range(96):
                start = perf_counter_ns()
                s.post("wheel", 0, 38 if step % 24 < 12 else -38, area["x"], area["y"])
                if step >= 24:
                    times.append((perf_counter_ns() - start) / 1e6)
            results[name] = times
        assert s.post("editor")["scroll"] < 1
        return results


def pulse_samples(s):
    """Measure through presentation. The second reply is the queue fence."""
    data = {}
    for label in ("source", "explore", "preview"):
        c = next(row for row in s.post("controls")["controls"] if row["name"] == label)
        for count in (1, 4, 12, 24):
            times, frames = [], []
            pos = s.post("window", "inspect")["counts"]["panes"]
            for step in range(20):
                delta = 4.125 if step % 4 < 2 else -4.125
                start = perf_counter_ns()
                s.post("window", "wheel", "editor", c["x"], c["y"], 0, delta, count)
                seen = s.post("window", "inspect")["counts"]["panes"]
                elapsed = (perf_counter_ns() - start) / 1e6
                if step >= 4:
                    times.append(elapsed)
                    frames.append(seen - pos)
                pos = seen
            assert s.post("editor")["scroll"] < .1
            assert s.post("geometry")["top"] < .1
            data[f"{label} x{count} frames {median(frames):g}"] = times
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--burst", action="store_true", help="Profile precision wheel delivery through the host")
    args = configure(parser)
    before, after = args.baseline.resolve(), args.binary
    samples = {}
    for n in range(4):
        for binary in (before, after) if n % 2 == 0 else (after, before):
            args.binary = binary
            for name, data in exercise(args).items():
                samples.setdefault((binary, name), []).extend(data)
    for (binary, name), data in samples.items():
        print(
            binary.name,
            name,
            len(data),
            f"p50 {median(data):.2f} ms",
            f"p95 {quantiles(data, n=20, method='inclusive')[18]:.2f} ms",
        )
