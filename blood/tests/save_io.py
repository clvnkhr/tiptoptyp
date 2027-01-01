"""Exercise the actual file coordinator, Blood input and write admission."""
import argparse
from contextlib import contextmanager
from pathlib import Path
import select
import statistics
import subprocess
import threading
import time

from document import EVIDENCE, configure, wait_for, workspace
from tab_strip import check_preview, chrome, order
from explorer import target

PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "tinymist_configuration": {"formatterMode": "disable"}}
BASE = "= Notes\n\nOriginal.\n"
SNAPSHOT = BASE + "\nFirst draft 🍏.\n"
NEXT = SNAPSHOT + "\nNew edit.\n"


def build_gate():
    gate = EVIDENCE / "save_gate"
    source = Path(__file__).with_name("save_gate.m")
    if not gate.exists() or source.stat().st_mtime_ns > gate.stat().st_mtime_ns:
        subprocess.run(["xcrun", "clang", "-fobjc-arc", "-Wall", "-Wextra", "-Werror", source,
                        "-framework", "Foundation", "-o", gate], check=True)
    return gate


@contextmanager
def hold(path, *, writing=False):
    with subprocess.Popen([build_gate(), path] + (["write"] if writing else []), stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
        try:
            assert select.select([p.stdout], [], [], 5)[0] and p.stdout.readline() == "ready\n", "Cannot coordinate file"
            yield p
        finally:
            if not p.stdin.closed:
                p.stdin.close()
            assert p.wait(timeout=6) == 0


def pending(s):
    return s.post("saving")["saving"]


def finished(s):
    return s.post("wait", "save", 10000)["saved"]


def render(s, opts):
    s.renderer("Tinymist" if opts.interactive else "PDFium")


def typing(opts):
    with workspace("Saving.typ", BASE, opts, profile=PROFILE) as s:
        render(s, opts)
        s.replace(SNAPSHOT)
        with hold(s.path):
            s.key("cmd+s")
            first = pending(s)
            assert first["ticket"] and first["count"] == 1
            s.key("cmd+s")
            assert pending(s) == first
            s.replace(NEXT)
            s.select(2, 5)
            assert s.path.read_text() == BASE and pending(s) == first
            s.key("cmd+w")
            assert order(s) == [s.path.name] and not s.post("state")["modal"]
            assert s.selection() == [2, 5]
            wait_for("coordinated temporary file", lambda: list(s.path.parent.glob(".tiptoptyp-*")))
            stage, = s.path.parent.glob(".tiptoptyp-*")
            s.trigger("workspace.refresh")
            assert target(s, s.path.name) and not target(s, stage.name)
            if opts.capture:
                s.snapshot("writing")
        assert not finished(s) and s.path.read_text() == SNAPSHOT
        assert s.source() == NEXT and s.selection() == [2, 5] and chrome(s)["tabs"][0]["dirty"]
        s.key("cmd+z")
        assert s.source() == SNAPSHOT and not chrome(s)["tabs"][0]["dirty"]
        s.key("cmd+shift+z")
        s.key("cmd+s")
        assert finished(s) and s.path.read_text() == NEXT and s.source() == NEXT
    print("PASS blocked save, responsive typing and selection, duplicate request, rejected close, exact baseline and retry", flush=True)


def cancel(opts):
    with workspace("Cancel.typ", BASE, opts, profile=PROFILE) as s:
        render(s, opts)
        for _ in range(2):
            s.replace(SNAPSHOT)
            with hold(s.path):
                s.key("cmd+s")
                wait_for("writing", lambda: pending(s)["ticket"] != 0)
                s.trigger("file.cancel_save")
                s.trigger("file.cancel_save")
            assert not finished(s) and s.source() == SNAPSHOT and s.path.read_text() == BASE
            assert not list(s.path.parent.glob(".tiptoptyp-*"))
            s.replace(BASE)
        s.replace(NEXT)
        s.key("cmd+s")
        assert finished(s) and s.path.read_text() == NEXT
    print("PASS repeated cancellation before replacement, cleaned staging files and successful retry", flush=True)


def owners(opts):
    with workspace("Owner.typ", BASE, opts, profile=PROFILE, files={"Other.typ": "Other.\n"}) as s:
        render(s, opts)
        other = s.path.with_name("Other.typ")
        s.replace(SNAPSHOT)
        with hold(s.path):
            s.key("cmd+s")
            first = pending(s)
            s.post("open", str(other))
            wait_for("switch tabs", lambda: s.focused(other.name))
            assert pending(s)["count"] == 1 and not pending(s)["ticket"] and pending(s)["owner"] != first["owner"]
            s.replace("Modified.\n")
            s.key("cmd+s")
            wait_for("independent writer", lambda: other.read_text() == "Modified.\n" and pending(s)["count"] == 1)
            assert s.source() == "Modified.\n" and s.path.read_text() == BASE
        assert finished(s) and s.source() == "Modified.\n" and s.path.read_text() == SNAPSHOT
        assert not any(t["dirty"] for t in chrome(s)["tabs"])
        s.post("open", str(s.path))
        s.replace(NEXT)
        with hold(s.path):
            s.key("cmd+s")
            assert pending(s)["ticket"]
            s.post("open", str(other))
            wait_for("other tab", lambda: s.focused(other.name))
            s.path.write_text("External change.\n")
        wait_for("conflict", lambda: not pending(s)["count"])
        assert not s.post("state")["modal"] and s.source() == "Modified.\n"
        s.post("open", str(s.path))
        assert s.source() == NEXT and s.path.read_text() == "External change.\n"
        s.key("cmd+s")
        wait_for("review conflict", lambda: s.focused("has changed on disk"))
        s.button("Use Disk Version")
        assert s.source() == s.path.read_text() == "External change.\n"
    print("PASS independent owners, no surprise modal on another tab, external conflict and manual recovery", flush=True)


def copy_over(opts):
    with workspace("Source.typ", BASE, opts, profile=PROFILE, files={"Copy.typ": "Other.\n"}) as s:
        render(s, opts)
        copy = s.path.with_name("Copy.typ")
        s.replace(SNAPSHOT)
        with hold(copy):
            s.post("save-as", str(copy))
            wait_for("existing destination", lambda: s.focused(f"{copy.name} already exists"))
            s.button("Overwrite")
            wait_for("copy writing", lambda: pending(s)["ticket"] != 0)
            s.replace(NEXT)
            assert copy.read_text() == "Other.\n" and s.path.read_text() == BASE
        assert not finished(s) and s.source() == NEXT and copy.read_text() == SNAPSHOT
        assert order(s) == [copy.name] and chrome(s)["tabs"][0]["dirty"]
        s.key("cmd+s")
        assert finished(s) and copy.read_text() == NEXT and s.path.read_text() == BASE
    print("PASS Save As replacement stays responsive and binds only the submitted bytes to the new path", flush=True)


def save_before_close(opts):
    with workspace("Closing.typ", BASE, opts, profile=PROFILE, files={"Keep.typ": "Keep.\n"}) as s:
        render(s, opts)
        other = s.path.with_name("Keep.typ")
        s.post("open", str(other))
        wait_for("keep tab", lambda: s.focused(other.name))
        s.post("open", str(s.path))
        s.replace(SNAPSHOT)
        with hold(s.path):
            s.key("cmd+w")
            wait_for("confirm save", lambda: s.focused("Save changes to"))
            s.button("Save")
            assert pending(s)["ticket"]
            s.replace(NEXT)
        assert not finished(s) and s.path.read_text() == SNAPSHOT
        assert s.source() == NEXT and len(order(s)) == 2
        s.key("cmd+w")
        wait_for("repeat save", lambda: s.focused("Save changes to"))
        s.button("Save")
        wait_for("saved and closed", lambda: order(s) == [other.name])
        check_preview(s, "Tinymist" if opts.interactive else "PDFium", chrome(s)["tabs"][0]["owner"], 1)
        assert s.source() == "Keep.\n" and s.path.read_text() == NEXT
    print("PASS close confirmation waits for the exact revision and leaves subsequent edits open", flush=True)


def vim_close(opts):
    with workspace("Vim.typ", BASE, opts, profile=PROFILE, files={"Nearby.typ": "Nearby.\n"}) as s:
        render(s, opts)
        other = s.path.with_name("Nearby.typ")
        s.post("open", str(other))
        wait_for("second tab", lambda: s.focused(other.name))
        s.post("open", str(s.path))
        s.replace(SNAPSHOT)
        s.trigger("editor.toggle_vim_mode")
        with hold(s.path):
            s.post("text", ":wq")
            s.key("enter")
            assert pending(s)["ticket"]
            s.post("open", str(other))
            wait_for("other tab", lambda: s.focused(other.name))
        assert finished(s) and len(order(s)) == 2 and s.source() == "Nearby.\n"
        s.post("open", str(s.path))
        wait_for("original tab", lambda: s.focused(s.path.name))
        s.post("text", ":wq")
        s.key("enter")
        wait_for("written tab closed", lambda: order(s) == [other.name])
        check_preview(s, "Tinymist" if opts.interactive else "PDFium", chrome(s)["tabs"][0]["owner"], 1)
        assert s.path.read_text() == SNAPSHOT and s.source() == "Nearby.\n"
    print("PASS Vim write-and-quit closes only the original tab when still active", flush=True)


def interrupted_quit(opts):
    with workspace("Later.typ", BASE, opts, profile=PROFILE) as s:
        render(s, opts)
        s.replace(SNAPSHOT)
        with hold(s.path):
            s.key("cmd+s")
            assert pending(s)["ticket"]
            s.post("quit")
            s.replace(NEXT)
        assert not finished(s) and s.source() == NEXT and s.path.read_text() == SNAPSHOT
        with hold(s.path):
            s.key("cmd+s")
            assert pending(s)["ticket"]
            s.post("quit")
            s.trigger("file.cancel_save")
        assert not finished(s) and s.source() == NEXT and s.path.read_text() == SNAPSHOT
        s.key("cmd+s")
        assert finished(s) and s.source() == s.path.read_text() == NEXT
    print("PASS later typing and cancellation both invalidate an earlier quit, followed by a successful save", flush=True)


def measure(opts):
    runs = []
    with workspace("Timing.typ", BASE, opts, profile=PROFILE) as s:
        render(s, opts)
        for i in range(opts.measure):
            value = SNAPSHOT + str(i) + "\n"
            s.replace(value)
            with hold(s.path) as gate:
                release = threading.Timer(2.0, gate.stdin.close)
                release.start()
                start = time.perf_counter()
                s.key("cmd+s")
                assert s.source() == value
                runs.append(round((time.perf_counter() - start) * 1000, 2))
                release.join()
            wait_for("save published", lambda: s.path.read_text() == value and not chrome(s)["tabs"][0]["dirty"])
        print("PASS hold 2000ms, Cmd+S to source reply (ms)", runs, "median", statistics.median(runs), flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--measure", type=int, choices=range(1, 31))
    options = configure(p)
    if options.measure:
        measure(options)
    else:
        typing(options)
        cancel(options)
        owners(options)
        interrupted_quit(options)
        copy_over(options)
        vim_close(options)
        save_before_close(options)
