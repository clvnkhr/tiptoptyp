"""Quit cleanly with live helpers, even after their UI owners have gone."""
import argparse
import ctypes
import os
from pathlib import Path
import tempfile
import time

from document import configure, workspace, wait_for
from runtime import libproc

TYP = "= Manuscript\n\nA short paragraph.\n"
TEX = "\\documentclass{article}\n\\begin{document}\nShort text.\n\\end{document}\n"
PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}


def alive(pid):
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


def children(app):
    pids = (ctypes.c_int * 128)()
    count = libproc.proc_listchildpids(app.pid, pids, ctypes.sizeof(pids))
    assert 0 <= count < len(pids)
    result = {}
    for pid in pids[:count]:
        name = ctypes.create_string_buffer(256)
        if pid > 0 and libproc.proc_name(pid, name, len(name)):
            result[name.value.decode().split("-")[0]] = pid
    return result


def servers(opts, typst):
    names = ["tinymist"] if typst else ["texlab", "badness"]
    name, source = ("Shutdown.typ", TYP) if typst else ("Shutdown.tex", TEX)
    with workspace(name, source, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if typst and opts.interactive else "PDFium")
        wait_for("live language servers", lambda: children(s.app).keys() >= set(names))
        active = children(s.app)
        pids = [active[name] for name in names]
        stamp = time.monotonic()
    elapsed = (time.monotonic() - stamp) * 1000
    wait_for("all language servers stopped", lambda: not any(map(alive, pids)), .4)
    print("PASS quit with", *names, f"in {elapsed:.1f} ms", flush=True)


def stubborn(opts, departure):
    # These private fixtures ignore TERM. Even on a broken build they
    # self-expire after five seconds. No signal is sent by the test.
    with tempfile.TemporaryDirectory(prefix="ttt quit ") as folder:
        env = {}
        receipts = []
        for name in ("badness", "texlab"):
            helper = Path(folder) / name
            receipt = helper.with_suffix(".pid")
            receipts.append(receipt)
            helper.write_text('#!/bin/sh\ntrap "" TERM\necho "$$" > "$0.pid"\nexec /bin/sleep 5\n')
            helper.chmod(0o700)
            env["TIPTOPTYP_" + name.upper()] = str(helper)
        files = {"Stop.tex": TEX, "Other.txt": "plain"}
        first = "Other.txt" if departure == "closing another window" else "Stop.tex"
        with workspace(first, files.pop(first), opts, files=files, profile=PROFILE, env=env) as s:
            if first == "Other.txt":
                s.trigger("file.new_window")
                wait_for("additional window", lambda: len(s.post("windows")["windows"]) == 2)
                s.post("open", str(s.path.with_name("Stop.tex")))
                wait_for("TeX window", lambda: s.focused("Stop.tex"))
            wait_for("both helpers started", lambda: all(f.exists() and f.stat().st_size for f in receipts), 4)
            pids = [int(f.read_text()) for f in receipts]
            assert len(set(pids)) == 2 and all(pid > 1 and os.getpgid(pid) == pid for pid in pids)
            if departure == "switching files":
                s.post("open", str(s.path.with_name("Other.txt")))
                assert s.focused("Other.txt")
            elif first == "Other.txt":
                s.trigger("window.close")
                wait_for("original window", lambda: s.focused("Other.txt"))
                assert s.source() == "plain"
            assert all(map(alive, pids))
            stamp = time.monotonic()
        elapsed = time.monotonic() - stamp
        assert elapsed < 3, elapsed
        wait_for("cancelled helpers gone after editor exit", lambda: not any(map(alive, pids)), .4)
        print("PASS bounded shutdown with two TERM-resistant helpers", departure, flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    for typst in (True, False):
        servers(options, typst)
    for departure in ("quitting", "switching files", "closing another window"):
        stubborn(options, departure)
