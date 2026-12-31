"""Alternate optimized builds. Time real edits through a private Blood Metal host."""

import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import platform
import subprocess
from time import perf_counter_ns

from document import ROOT, configure, wait_for, workspace
from effects import PROFILE, quiet
from effects_pacing import distribution, effects_pacing_fixture
from resize import settled

METRICS = ("model_us", "paint_us", "submit_us", "first_us")
NAVIGATION = ("inspect_us", "select_us", "vim_us")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fixture(document, scale):
    if document == "small":
        source = (ROOT / "docs/ui-snapshots/theme-fixture.typ").read_text()
        return source, (source.index("semantic") + 3, source.rindex("highlighted") + 3)
    if document == "latex":
        title = "\\documentclass{article}\n\\begin{document}\n\\section{Measurements}\n"
        section = "% δ 🍎 é\n" + "".join("% " + row + "\n" for row in effects_pacing_fixture().splitlines())
        source = title + section*scale + "We study $\\int x^2\\,dx$ near the endpoint.\n\\end{document}\n"
        return source, (source.index("amplitude", len(source)//2) + 4, source.rindex("study") + 2)
    if document == "paper":
        block = "".join(f"#let sample{i}(i, v) = (i / 2, v * 3)\n"
                        "// Row amplitude after the equilateral structure of Fourier series.\n"
                        for i in range(112 * scale))
        prose = "We study $integral x^2 dif x$ under a suitable assumption about measurements.\n"
        source = "= A draft\n" + block + prose + "== Results\n" + block + prose
        return source, (source.index("study") + 2, source.rindex("study") + 2)
    if document == "article":
        source = '#set heading(numbering: "1.")\n' + "".join(
            f"= Measurement {i} <trial-{i}>\n"
            f"See @trial-{max(i - 1, 0)} and @trial-0 for the original assumptions.\n\n"
            "We study $integral x^2 dif x$ under a suitable assumption about measurements.\n"
            "This argument allows us to estimate the error for small positive δ.\n\n"
            for i in range(64 * scale))
        return source, (source.index("study", len(source)//2) + 2, source.rindex("study") + 2)
    prefix = "```py\nprint('ex')\n```\n" if document == "fence" else ""
    source = prefix + ("= δ 🍎 é\n" + effects_pacing_fixture(typst=True))*scale + "\n\n" + "test "*70
    if document == "examples":
        source = source.replace("Pacing tail ", "\n```py\nprint('test')\n```\nPacing tail ")
    if document == "unicode":
        source = source.replace("alpha beta gamma", "α β γ (café, 猫, 🍎)")
    return source, (source.index("amplitude", len(source)//2) + 4, len(source))


def navigate(s, units):
    """Separate CLI conversion costs from Vim cursor motion through the editor."""
    times = []
    for key in NAVIGATION:
        if key == "vim_us":
            s.trigger("editor.toggle_vim_mode")
        samples = []
        for i in range(72):
            start = perf_counter_ns()
            if key == "inspect_us":
                selection = s.post("state")["selection"]
            elif key == "select_us":
                s.select(units + 1 - i % 2)
            else:
                s.post("text", "lh"[i % 2])
            samples.append((perf_counter_ns() - start) // 1000)
            if key == "inspect_us":
                assert selection == [units, 0]
            elif i < 2 or i == 71:
                assert s.selection() == [units + 1 - i % 2, 0]
        if key == "vim_us":
            s.trigger("editor.toggle_vim_mode")
        times.append(samples[8:])
    return [dict(zip(NAVIGATION, row, strict=True)) for row in zip(*times, strict=True)]


def wait_writing(s):
    services = s.post("wait", "writing", 60000)
    assert services["ltex"] and not services["harper"]
    writing = s.post("writing")["writing"]
    assert writing["server"] == "ready" and writing["phase"] == "finished" and not writing["error"]


def exercise(opts, source, positions):
    fx = {"enabled": not opts.off}
    if opts.motion:
        fx.update(cursor_input="Caret", cursor_afterburner=True, cursor_trail="Wake")
    profile = dict(PROFILE, english_grammar=False, ltex={"enabled": opts.ltex}, editor_effects=fx)
    renderer = "Tinymist" if opts.interactive else "PDFium"
    name = "EditBench.tex" if opts.document == "latex" else "EditBench.typ"
    with workspace(name, source, opts, profile=profile, extra=("--ui-theme", "blood-dark")) as s:
        s.renderer(renderer)
        s.post("resize", 1512, 877)
        settled(s, 1)
        if opts.ltex:
            wait_writing(s)
        memory = {}
        if opts.memory:
            from runtime import tree_sample
            quiet(s)
            memory["ready"] = tree_sample(s.app.pid)
        results = {}
        for loc, pos in zip(("middle", "end"), positions):
            units = len(source[:pos].encode("utf-16-le"))//2
            s.select(units)
            quiet(s)
            if opts.document == "article":
                def current():
                    data = s.post("tex-hints")
                    return len(data["labels"]) == 64 * opts.scale and data["hints"] and not data["provisional"]
                wait_for("current labels and visible inline hints", current, 20)
            assert s.selection() == [units, 0]
            if opts.navigation:
                results[loc] = navigate(s, units)
                assert s.source() == source and s.selection() == [units, 0]
                continue
            if opts.history:
                s.post("paste", "x")
                s.key("cmd+z")
                quiet(s)
                assert s.source() == source and s.selection() == [units, 0]
            s.post("latency", "begin")
            if opts.history:
                for _ in range(40):
                    s.post("window", "key", "editor", "cmd+shift+z")
                    s.post("window", "key", "editor", "cmd+z")
            elif opts.motion:
                for _ in range(5):
                    s.post("window", "repeat", "editor", "left", 8)
                    s.post("window", "repeat", "editor", "right", 8)
            else:
                # Each pair restores the text. No sleep controls input ordering.
                for _ in range(40):
                    s.post("commit", "x")
                    s.post("window", "key", "editor", "backspace")
            frames = s.post("latency")["frames"]
            s.post("latency", "end")
            assert len(frames) == 80
            assert all(f["ink"] == f["retained"] and f["deferred"] == (not opts.off) for f in frames), frames[:2]
            assert s.source() == source and s.selection() == [units, 0]
            results[loc] = frames[16:]
            print("  ", loc, "model", distribution([f["model_us"] for f in frames[16:]]),
                  "first", distribution([f["first_us"] for f in frames[16:]]), flush=True)
        if opts.memory:
            # Return to the same view. Sampling is entirely outside the
            # input measurements, after the final effect and preview.
            s.select(0)
            quiet(s)
            if opts.ltex:
                wait_writing(s)
            s.renderer(renderer)
            settled(s, 1)
            memory["after"] = tree_sample(s.app.pid)
            assert s.source() == source
        assert s.path.read_bytes() == source.encode()
        return {"frames": results, "memory": memory}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--baseline", type=Path, required=True)
    p.add_argument("--rounds", type=int, default=4, choices=(2, 4, 6))
    p.add_argument("--scale", type=int, default=4, choices=(1, 2, 4, 8, 16))
    p.add_argument("--document", choices=("plain", "small", "fence", "paper", "article", "unicode", "latex", "examples"), default="plain")
    action = p.add_mutually_exclusive_group()
    action.add_argument("--history", action="store_true", help="Alternate undo and redo")
    action.add_argument("--motion", action="store_true", help="Measure repeated caret movement")
    action.add_argument("--navigation", action="store_true", help="Time UTF-16 inspection, selection and Vim motion")
    p.add_argument("--crlf", action="store_true", help="Use Windows line endings")
    p.add_argument("--off", action="store_true", help="Disable editing effects")
    p.add_argument("--ltex", action="store_true", help="Enable LTeX+ and wait for the writing service before input")
    p.add_argument("--memory", action="store_true", help="Sample the editor and helpers before and after both positions")
    p.add_argument("--output", type=Path)
    opts = configure(p)
    if opts.document == "latex" and opts.interactive:
        p.error("LaTeX uses PDFium")
    bins = {"before": opts.baseline.resolve(), "after": opts.binary}
    source, positions = fixture(opts.document, opts.scale)
    if opts.navigation and positions[1] == len(source):
        positions = positions[0], source.rindex("test ") + 1
    if opts.crlf:
        positions = tuple(p + source.count("\n", 0, p) for p in positions)
        source = source.replace("\n", "\r\n")
    hashes = {name: digest(path) for name, path in bins.items()}
    report = {"document": opts.document, "motion": opts.motion, "history": opts.history,
              "navigation": opts.navigation, "positions": positions,
              "cpu": subprocess.check_output(["/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"],
                                             text=True).strip(),
              "os": platform.mac_ver()[0], "builds": hashes, "bytes": len(source.encode()),
              "effects": not opts.off, "ltex": opts.ltex, "crlf": opts.crlf,
              "renderer": "Tinymist" if opts.interactive else "PDFium",
              "fixture_sha256": hashlib.sha256(source.encode()).hexdigest(), "runs": []}
    samples = defaultdict(list)
    for i in range(opts.rounds):
        for name in (("before", "after") if i % 2 == 0 else ("after", "before")):
            opts.binary = bins[name]
            print(name, i+1, report["bytes"], flush=True)
            run = exercise(opts, source, positions)
            assert digest(opts.binary) == hashes[name], "Build changed during the run"
            report["runs"].append(dict(build=name, **run))
            for phase, m in run["memory"].items():
                print(phase, "MiB", round(m["tree_mib"], 1),
                      {role: round(size, 1) for role, size in m["roles_mib"].items()})
            for loc, data in run["frames"].items():
                samples[name, loc].extend(data)
    for loc in ("middle", "end"):
        for name in bins:
            metrics = NAVIGATION if opts.navigation else METRICS
            values = {key: distribution([f[key] for f in samples[name, loc]]) for key in metrics}
            print(name, loc, json.dumps(values))
    if opts.output:
        opts.output.write_text(json.dumps(report, indent=2)+"\n")


if __name__ == "__main__":
    main()
