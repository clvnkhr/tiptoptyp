"""Matched, cursor-free scroll probe. Times include the CLI and rendering."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import platform
from statistics import median, quantiles
from time import perf_counter_ns

from document import configure, workspace


def scroll_fixture(syntax):
    if not syntax:
        return "= Heading\n" + "Lorem ipsum dolor sit amet.\n" * 600
    rows = [f"#let wave{i}(x, a: 0, b: 1) = (a + b*x, (x+1) * (x-1), calc.pow(x, 2), (1, 2, 3))\n"
            for i in range(1600)]
    for i in range(0, len(rows), 8):
        rows[i] = f"A measurement {i} with $alpha beta + gamma$ and $integral x^2 dif x$.\n"
    return "= Trial\n" + "".join(rows)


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
        scroll_fixture(opts.syntax),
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
        def first_file():
            return next(c for c in s.post("controls")["controls"] if c["name"] == "explore")
        rail = first_file()
        results = {}
        for name, area in (("editor", source), ("files", rail)):
            times = []
            # Exact row multiples make the distances match the pre-upgrade build.
            for step in range(96):
                start = perf_counter_ns()
                s.post("wheel", 0, 38 if step % 24 < 12 else -38, area["x"], area["y"])
                if step >= 24:
                    times.append((perf_counter_ns() - start) / 1e6)
                elif step == 11:
                    if name == "editor":
                        assert abs(s.post("editor")["scroll"] - 12 * 38) < .01
                    else:
                        assert first_file()["hint"] != rail["hint"]
            results[name] = times
        assert s.post("editor")["scroll"] < 1
        assert first_file()["hint"] == rail["hint"]
        assert s.source() == scroll_fixture(opts.syntax)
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


def verify_scroll(args, before, after):
    """Compare the editor only, excluding the native track and asynchronous preview."""
    from effects import quiet
    from resize import settled
    from sticky import scroll, strip
    from window_alignment import pixels

    text = scroll_fixture(True)
    profile = dict(auto_save=False, ltex={"enabled": False}, english_grammar=False,
                   floating_status_history=False, editor_effects={"enabled": False})

    def comparisons(binary):
        args.binary = binary
        frames = []
        with workspace("Compare.typ", text, args, profile=profile, extra=("--ui-theme", "blood-dark")) as s:
            s.renderer("Tinymist" if args.interactive else "PDFium")
            s.post("resize", 1280, 820)
            settled(s, 1)
            s.key("cmd+down")
            quiet(s)
            row = s.post("editor")["lineHeight"]

            def capture(pos, pins, height=None):
                box = s.controls()["source"]
                snap = s.post("snapshot")
                image = strip(pixels(binary, snap), box, 0, height or box["height"])
                editor = s.post("editor")
                markers = {name: editor[name] for name in ("headers", "pair", "orphans")}
                frames.append((sha256(image).hexdigest(), pins, markers, snap["path"]))
                print("Capture", binary.name, pos, snap["path"], flush=True)

            for pos in (0, 1, 2.5, 5, 8, 10.5, 22, 32.5, 77.5, 83, 79, 2.5, 0):
                capture(pos, scroll(s, pos * row))
            # These edits force a fresh style pass with a nearby heading.
            # Compare the pin and adjacent rows above the blinking caret.
            at = text.index("measurement 8 ") + 4
            s.select(at)
            scroll(s, 4.5 * row)
            for op in ("edit", "undo"):
                if op == "edit":
                    s.post("commit", "x")
                else:
                    s.key("cmd+z")
                editor = s.post("editor")
                assert abs(editor["scroll"] - 4.5 * row) < .01 and editor["stickyRows"]
                capture(op, editor["stickyRows"], 3 * row)
            assert s.source() == text
        return frames

    baseline = comparisons(before)
    candidate = comparisons(after)
    for left, right in zip(baseline, candidate, strict=True):
        assert left[:-1] == right[:-1], (left[-1], right[-1])
    print("PASS", len(candidate), "matching editor pixel buffers, sticky rows and visible markers", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--output", type=Path, help="Save per-run milliseconds and both executable digests")
    parser.add_argument("--rounds", type=int, choices=(2, 4, 6, 8), help="Processes per build")
    parser.add_argument("--syntax", action="store_true", help="Scroll a mix of definitions and equations")
    workload = parser.add_mutually_exclusive_group()
    workload.add_argument("--git", action="store_true", help="Scroll 155 sparse changes in a 4,200-line document")
    workload.add_argument("--burst", action="store_true", help="Profile precision wheel delivery through the host")
    args = configure(parser)
    if args.syntax and args.git:
        parser.error("--git has its own source fixture")
    before, after = args.baseline.resolve(), args.binary
    builds = {path: sha256(path.read_bytes()).hexdigest() for path in (before, after)}
    report = dict(macOS=platform.mac_ver()[0], machine=platform.machine(),
                  renderer="Tinymist" if args.interactive else "PDFium",
                  syntax=args.syntax, burst=args.burst, git=args.git,
                  before=builds[before], after=builds[after], runs=[])
    samples = {}
    run = git_samples if args.git else exercise
    for n in range(args.rounds or (2 if args.git else 4)):
        for binary in (before, after) if n % 2 == 0 else (after, before):
            args.binary = binary
            series = run(args)
            assert sha256(binary.read_bytes()).hexdigest() == builds[binary], "Build changed during the run"
            report["runs"].append(dict(build=builds[binary], ms=series))
            for name, data in series.items():
                samples.setdefault((binary, name), []).extend(data)
    for (binary, name), data in samples.items():
        print(
            binary.name,
            name,
            len(data),
            f"p50 {median(data):.2f} ms",
            f"p95 {quantiles(data, n=20, method='inclusive')[18]:.2f} ms",
        )
    if args.capture and args.syntax:
        verify_scroll(args, before, after)
    if args.output:
        args.output.write_text(json.dumps(report, indent=2)+"\n")
