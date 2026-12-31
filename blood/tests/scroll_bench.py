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


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", type=Path, required=True)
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
