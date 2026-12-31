"""Opt-in isolated measurement of the optimized Blood app and its own children."""

import argparse
from collections import Counter
import ctypes
import errno
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

from desktop import EVIDENCE, ROOT, Session


class Usage(ctypes.Structure):
    # macOS sys/resource.h, rusage_info_v0
    _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [
        (field, ctypes.c_uint64) for field in (
            "user", "system", "idle", "interrupts", "pageins", "wired", "resident",
            "physical", "started", "exited",
        )
    ]


libproc = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)


def process_footprints(pid, *, names=False, child=False):
    """macOS physical footprint for this test process and its descendants only."""
    info = Usage()
    if libproc.proc_pid_rusage(pid, 0, ctypes.byref(info)):
        # Short-lived compiler helpers can exit since proc_listchildpids.
        if child and ctypes.get_errno() == errno.ESRCH:
            return
        raise OSError(ctypes.get_errno(), "proc_pid_rusage")
    role = "editor"
    if child and names:
        name = ctypes.create_string_buffer(256)
        libproc.proc_name(pid, name, len(name))
        role = name.value.decode(errors="replace") or "helper"
    yield role, info.physical
    children = (ctypes.c_int * 128)()
    n = libproc.proc_listchildpids(pid, children, ctypes.sizeof(children))
    if not 0 <= n < len(children):
        raise ValueError("Unexpected process count")
    for sub in children[:n]:
        if sub > 0:
            yield from process_footprints(sub, names=names, child=True)


def usage(pid):
    return [size for _, size in process_footprints(pid)]


def tree_sample(pid):
    """Observe the same five snapshots for the total and per-executable medians."""
    rows, counts = [], []
    for _ in range(5):
        time.sleep(.2)
        by_role = Counter()
        processes = list(process_footprints(pid, names=True))
        counts.append(len(processes))
        for name, size in processes:
            by_role[name] += size
        rows.append(dict(by_role))
    roles = sorted(set().union(*rows))
    return {
        "tree_mib": statistics.median(sum(row.values()) for row in rows) / 2**20,
        "roles_mib": {role: statistics.median(row.get(role, 0) for row in rows) / 2**20 for role in roles},
        "bytes": rows,
        "processes": counts,
    }


def measure(binary, renderer, grammar):
    with tempfile.TemporaryDirectory(prefix="ttt runtime ") as folder:
        path = Path(folder).resolve() / "fixture.typ"
        path.write_bytes((ROOT / "docs/ui-snapshots/theme-fixture.typ").read_bytes())
        if not grammar:
            prefs = path.parent / "prefs"
            prefs.mkdir()
            prefs.joinpath("app.ron").write_text(json.dumps({
                "tiptoptyp.settings.v1": json.dumps({"ltex": {"enabled": False}})
            }))
        log = EVIDENCE / f"runtime-{renderer}-{'default' if grammar else 'no-grammar'}.log"
        with log.open("w") as stream:
            cmd = [binary, "drive", "--" + renderer, "--data-dir", path.parent / "prefs", path]
            env = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
                   "TIPTOPTYP_UI_TRACE": "0"}
            t0 = time.perf_counter_ns()
            app = subprocess.Popen(cmd, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                   stderr=stream, start_new_session=True, env=env)
            try:
                s = Session(app, path)
                state = s.post("state")
                ready = time.perf_counter_ns()
                assert state["window"]["hidden"] and state["owner"] > 0, state
                preview = s.post("wait", "preview", 15000)["preview"]
                rendered = time.perf_counter_ns()
                assert preview["painted"] and ("PDFium" in preview["renderer"]) == (renderer == "pdfium")
                writing = s.post("wait", "writing", 60000)
                settled = time.perf_counter_ns()
                assert writing["ltex"] == grammar and not writing["harper"]
                if grammar:
                    status = s.post("writing")["writing"]
                    assert status["server"] == "ready" and status["phase"] == "finished" and not status["error"]
                samples = tree_sample(app.pid)
                s.post("select", 0, 0)
                edits = []
                for i in range(48):
                    start = time.perf_counter_ns()
                    s.post("text", "x")
                    selection = s.post("state")["selection"]
                    edits.append((time.perf_counter_ns() - start) / 1e6)
                    assert selection == [i + 1, 0], selection
                assert s.post("source")["source"] == "x" * 48 + path.read_text()
                for _ in range(48):
                    s.post("key", "cmd+z")
                assert s.post("source")["source"] == path.read_text()
                s.post("quit")
                assert app.wait(timeout=10) == 0
                return {
                    "renderer": preview["renderer"], "ready_ms": (ready - t0) / 1e6,
                    "first_preview_ms": (rendered - t0) / 1e6,
                    "ltex": grammar,
                    "writing_ms": (settled - t0) / 1e6 if grammar else None,
                    "main_mib": samples["roles_mib"]["editor"],
                    "tree_mib": samples["tree_mib"],
                    "roles_mib": samples["roles_mib"],
                    "processes": samples["processes"],
                    "edit_roundtrip_p50_ms": statistics.median(edits),
                    "edit_roundtrip_p95_ms": sorted(edits)[45],
                }
            finally:
                if app.poll() is None:
                    app.terminate()
                    app.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/ttt")
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--no-grammar", action="store_true", help="Disable the default LTeX+ service")
    args = parser.parse_args()
    EVIDENCE.mkdir(exist_ok=True, parents=True)
    print("Build", hashlib.sha256(args.binary.read_bytes()).hexdigest(), flush=True)
    for run in range(args.runs):
        for mode in ("pdfium", "partial"):
            print(json.dumps(measure(args.binary.resolve(), mode, not args.no_grammar)), flush=True)
