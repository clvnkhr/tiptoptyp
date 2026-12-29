"""Measure the edited frame, the first visible page and completion of syntax work."""
import argparse
import hashlib
from pathlib import Path
from statistics import median
import time

from document import configure, workspace
from source_languages import PRIMARY, PROFILE, open_file, close

SAMPLE = "".join(f"answer_{i} = pow({i}, 2) # estimate\n" for i in range(5000))


def now():
    return time.perf_counter() * 1000


def trial(options, reference):
    prefs = dict(PROFILE, auto_save=False, line_wrap=False)
    with workspace("Paper.typ", PRIMARY, options, files={"notes.py": SAMPLE},
                   extra=("--ui-theme", "forest-dark"), profile=prefs) as s:
        s.post("resize", 1152, 640)
        s.renderer("Tinymist" if options.interactive else "PDFium")
        start = now()
        d = open_file(s, "notes.py")
        opened = now() - start
        if not reference:
            assert d["syntax"] == "Python" and not d["syntaxLimited"]
        s.select(0)

        def edit():
            start = now()
            s.post("text", "m")
            selection = s.selection()
            elapsed = now() - start
            assert selection == [1, 0], selection
            s.key("cmd+z")
            assert s.source() == SAMPLE
            return elapsed

        edit()
        edits = [edit() for _ in range(10)]
        start = now()
        s.post("wheel", 0, d["lineHeight"] * 2050)
        result = s.post("editor")
        first = now() - start
        assert abs(result["scroll"] - d["lineHeight"] * 2050) < .02
        while result.get("syntaxPending"):
            assert now() - start < 10000
            time.sleep(.002)
            result = s.post("editor")
        settled = now() - start
        assert not result.get("syntaxLimited")
        rows = []
        for i in range(20):
            start = now()
            s.post("wheel", 0, d["lineHeight"])
            check = s.post("editor")
            rows.append(now() - start)
            assert abs(check["scroll"] - d["lineHeight"] * (2051 + i)) < .02
            if not reference:
                assert check["syntaxLines"] - result["syntaxLines"] <= i + 1 and not check["syntaxPending"]
        close(s)
    return dict(opened=[opened], edits=edits, first=[first], settled=[settled], rows=rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", type=Path, help="Optimized app without generic highlighting")
    parser.add_argument("--repeat", type=int, choices=range(1, 101), default=5)
    opts = configure(parser)
    versions = {"candidate": opts.binary}
    if opts.baseline:
        versions["baseline"] = opts.baseline.resolve()
    report = {name: [] for name in versions}
    for run in range(opts.repeat):
        order = list(versions) if run % 2 else list(reversed(versions))
        for name in order:
            opts.binary = versions[name]
            row = trial(opts, name == "baseline")
            report[name].append(row)
            print(name, run + 1, {key: round(median(values), 2) for key, values in row.items()}, flush=True)
    for name in versions:
        print(name, hashlib.sha256(versions[name].read_bytes()).hexdigest())
        for field in report[name][0]:
            series = [v for r in report[name] for v in r[field]]
            print(field, len(series), "median ms", round(median(series), 2), "max ms", round(max(series), 2))
