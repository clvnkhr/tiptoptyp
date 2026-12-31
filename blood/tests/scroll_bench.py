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


def timed_bursts(s, c, count, *, distance=4.125, sweep=2, warmup=4, measured=16):
    """Measure through presentation. The second reply is the queue fence."""
    times, frames = [], []
    pos = s.post("window", "inspect")["counts"]["panes"]
    for step in range(warmup + measured):
        delta = distance if step % (2 * sweep) < sweep else -distance
        start = perf_counter_ns()
        s.post("window", "wheel", "editor", c["x"], c["y"], 0, delta, count)
        seen = s.post("window", "inspect")["counts"]["panes"]
        elapsed = (perf_counter_ns() - start) / 1e6
        if step >= warmup:
            times.append(elapsed)
            frames.append(seen - pos)
        pos = seen
    return times, frames


def git_samples(opts):
    """Repeatedly scroll the same 155 changes in a real, isolated repository."""
    from git_diff_ui import PROFILE, repository, status

    lines = [("= Section " if i % 200 == 0 else "Measurement ") + f"{i}\n" for i in range(4200)]
    source = "".join(lines)
    changes = range(12, len(lines) - 5, 27)
    for i in changes:
        lines[i] = f"Interpolated {i}.\n"
    edited = "".join(lines)
    with repository(opts, source, edited, dict(PROFILE, english_grammar=False)) as (s, _, _):
        s.post("resize", 1280, 820)
        s.trigger("view.code")
        assert len(status(s)["hunks"]) == len(changes)
        assert s.post("editor")["scroll"] < .1
        times, frames = timed_bursts(s, s.controls()["source"], 8, distance=5.25, sweep=11, warmup=22, measured=66)
        assert s.post("editor")["scroll"] < .1 and s.source() == edited
        return {f"Git x8 frames {median(frames):g}": times}


def pulse_samples(s):
    data = {}
    for label in ("source", "explore", "preview"):
        c = next(row for row in s.post("controls")["controls"] if row["name"] == label)
        for count in (1, 4, 12, 24):
            times, frames = timed_bursts(s, c, count)
            assert s.post("editor")["scroll"] < .1
            assert s.post("geometry")["top"] < .1
            data[f"{label} x{count} frames {median(frames):g}"] = times
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", type=Path, required=True)
    workload = parser.add_mutually_exclusive_group()
    workload.add_argument("--git", action="store_true", help="Scroll 155 sparse changes in a 4,200-line document")
    workload.add_argument("--burst", action="store_true", help="Profile precision wheel delivery through the host")
    args = configure(parser)
    before, after = args.baseline.resolve(), args.binary
    samples = {}
    run = git_samples if args.git else exercise
    for n in range(2 if args.git else 4):
        for binary in (before, after) if n % 2 == 0 else (after, before):
            args.binary = binary
            for name, data in run(args).items():
                samples.setdefault((binary, name), []).extend(data)
    for (binary, name), data in samples.items():
        print(
            binary.name,
            name,
            len(data),
            f"p50 {median(data):.2f} ms",
            f"p95 {quantiles(data, n=20, method='inclusive')[18]:.2f} ms",
        )
