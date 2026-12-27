"""Repeat the 6 December Rust physical footprint workloads in private Blood UI sessions."""
import argparse
import hashlib
import json
import statistics
import time

from document import ROOT, configure, wait_for, workspace
from runtime import usage


def fixture(kind):
    if kind == "txt":
        return "Working notes\nMeasure the editor with a plain text document.\n"
    paragraph = ("We consider an increasing sequence of bounded operators. "
                 "These estimate remains valid on the smaller domain. "
                 "For a fixed positive radius, the conclusion follows from "
                 "the previous inequality and a finite covering argument.\n\n")
    heading = r"\section{{Estimate {}}}" if kind == "tex" else "= Estimate {}"
    body = "".join(heading.format(i) + "\n" + paragraph * 4 for i in range(1, 17))
    if kind == "tex":
        return "\\documentclass{article}\n\\begin{document}\n" + body + "\\end{document}\n"
    return body


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def readings(pid, ready, after):
    time.sleep(max(0, ready + after - time.monotonic()))
    data = []
    for i in range(5):
        if i:
            time.sleep(1)
        data.append(usage(pid))
    return {"tree_mib": statistics.median(map(sum, data)) / 2**20,
            "editor_mib": statistics.median(row[0] for row in data) / 2**20, "bytes": data}


def current(s, kind):
    if kind != "txt":
        preview = s.post("wait", "preview", 30000)["preview"]
        assert preview["painted"] and preview["renderer"] == ("Tinymist" if kind == "typ" else "PDFium")
    s.post("wait", "writing", 60000)
    g = s.post("writing")["writing"]
    assert g["ltex"] == (kind != "txt") and not g["error"], g["error"]
    if kind != "txt":
        assert g["phase"] == "finished" and g["server"] == "ready", g["server"]
    return g


def measure(kind, opts, reference):
    text = fixture(kind)
    assert digest(text) == reference["fixture_sha256"]
    profile = {"interface_theme": "Light", "light_theme": {"source": "builtin", "value": "catppuccin-latte"},
               "ltex": {"idle_timeout_seconds": 20}}
    opts.interactive = kind == "typ"
    started = time.monotonic()
    with workspace(f"footprint.{kind}", text, opts, profile=profile, env={"TIPTOPTYP_UI_TRACE": "0"}) as s:
        s.post("resize", 1400, 883)
        window = s.post("state")["window"]
        assert window["hidden"] and window["size"] == [1400, 883], window
        grammar = current(s, kind)
        ready = time.monotonic()
        report = {"kind": kind, "fixture_sha256": digest(text), "ready_seconds": ready - started,
                  "findings": len(grammar["findings"]), "warm": readings(s.app.pid, ready, 5)}
        if kind != "txt":
            report["idle"] = readings(s.app.pid, ready, 25)
            after = s.post("writing")["writing"]
            assert after["server"] == "stopped" and after["findings"] == grammar["findings"]
            extra = "\nA final result follows from the same estimate.\n"
            end = r"\end{document}"
            updated = text.replace(end, extra + end) if kind == "tex" else text + extra
            assert digest(updated) == reference["after_external_edit"]["fixture_sha256"]
            changed = time.monotonic()
            s.path.write_text(updated)
            wait_for("automatic source reload", lambda: s.source() == updated)
            final = current(s, kind)
            report["after_edit_seconds"] = time.monotonic() - changed
            assert final["key"] != after["key"] and final["request"] != after["request"]
            report["after_edit_findings"] = len(final["findings"])
        print(json.dumps(report), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only", choices=("txt", "typ", "tex"), action="append")
    options = configure(parser)
    path = ROOT / "docs/performance-results/app-memory-2026-12-06.json"
    baseline = json.loads(path.read_text())["after"]["lanes"]
    for ext in options.only or ("txt", "tex", "typ"):
        measure(ext, options, baseline[ext])
