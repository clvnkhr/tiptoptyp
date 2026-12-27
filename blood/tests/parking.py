"""Background presentation and PTY checks without switching system focus."""
import argparse
import subprocess
import sys
import time

from document import ROOT, configure, workspace, wait_for
from preview_jump import changed
from terminal import run, terminal

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_parked_panes_journey import (PARKED_PANES_DRAFT, PARKED_PANES_EDITED,
                                             PARKED_PANES_SOURCE)
from desktop_ui_journeys import PREVIEW_SOURCE

PROFILE = {"ltex": {"enabled": False}, "tex": {"compiler": "Tectonic"},
           "park_inactive_windows": True, "park_inactive_after_ms": 500,
           "floating_status_history": False, "auto_save": False}


def inspect(s, *window):
    return s.post("window", "inspect", *window)


def cpu(s):
    # ps reports CPU time used by the editor process at 10 ms resolution.
    v = subprocess.check_output(["/bin/ps", "-p", str(s.app.pid), "-o", "time="], text=True)
    minutes, seconds = v.strip().split(":")
    return round((60 * int(minutes) + float(seconds)) * 1000)


def background(s, enabled, opts):
    s.button("Terminal")
    run(s, """perl -e '$|=1; for (1..75) { print "parking row $_\\n"; select undef, undef, undef, .04 }'""")
    s.post("await", "parking row 2", 4000)
    s.button("source")
    s.select(2, 1)
    assert s.source() == PARKED_PANES_DRAFT
    owner = s.post("state")
    assert owner["chrome"]["tabs"][0]["dirty"] and owner["selection"] == [2, 1]
    began = time.monotonic()
    s.post("window", "deactivate")
    assert not inspect(s)["focused"]
    if enabled:
        wait_for("three retained panes", lambda: inspect(s)["parking"]["phase"] == "parked", 3)
    else:
        time.sleep(.65)
    elapsed = time.monotonic() - began
    assert elapsed >= .46, elapsed
    before = inspect(s)
    assert before["parking"]["phase"] == ("parked" if enabled else "engaged")
    assert all(before["parking"][p] == enabled for p in ("source", "explorer", "terminal"))
    assert before["preview"]["painted"] and before["preview"]["renderer"] == "PDFium"
    stream = terminal(s)
    t0 = cpu(s)
    time.sleep(1.2)
    spent = cpu(s) - t0
    after = inspect(s)
    assert not after["focused"] and before["preview"] == after["preview"] and before["window"] == after["window"]
    assert terminal(s)["id"] == stream["id"] and terminal(s)["text"] != stream["text"]
    assert s.selection() == [2, 1] and s.source() == PARKED_PANES_DRAFT and owner["owner"] == after["owner"]
    work = {k: after["counts"][k] - before["counts"][k] for k in after["counts"]}
    if enabled:
        assert work["uploads"] == 0 and work["panes"] == 0, work
    else:
        assert work["uploads"] > 3 and work["panes"] > 3, work
    print(f"parking={enabled} after={elapsed:.3f}s 1.2s editor_cpu_ms={spent} {work}", flush=True)
    s.post("await", "parking row 75", 5000)
    if opts.capture and enabled:
        s.snapshot("parked TeX")
    s.post("window", "activate")
    s.key("a")
    assert s.source() == PARKED_PANES_EDITED and s.selection() == [3, 0]
    assert inspect(s)["parking"]["phase"] == "engaged" and inspect(s)["focused"]
    s.key("cmd+z")
    assert s.source() == PARKED_PANES_DRAFT and s.selection() == [2, 1]
    assert s.path.read_text() == PARKED_PANES_SOURCE
    wait_for("fresh terminal texture", lambda: inspect(s)["counts"]["uploads"] > after["counts"]["uploads"])
    assert "parking row 75" in terminal(s)["text"]


def parking(opts):
    with workspace("journey.tex", PARKED_PANES_SOURCE, opts, profile=PROFILE) as s:
        s.renderer("PDFium")
        s.key("cmd+5")
        s.button("panel.terminal")
        s.post("await", "ttt> ", 5000)
        s.button("source")
        s.select(2)
        s.key("x")
        s.key("shift+left")
        assert s.source() == PARKED_PANES_DRAFT and s.selection() == [2, 1]
        s.renderer("PDFium")
        s.post("window", "deactivate")
        time.sleep(.15)
        s.post("window", "activate")
        time.sleep(.45)
        assert inspect(s)["parking"]["phase"] == "engaged"
        background(s, True, opts)
        changed(s, "park_inactive_windows", False)
        s.renderer("PDFium")
        background(s, False, opts)
        s.restore()
    print("PASS parked_panes, cancelled deadline, terminal drain, activation, selection, Undo and opt-out", flush=True)

def render_inactive(s, parent=None):
    owner = inspect(s)
    assert owner["focused"] and owner["preview"]["count"] == 3
    s.key("cmd+,")
    s.post("text", "preview_preference")
    assert s.focused("Settings")
    wait_for("inactive editor under Settings", lambda: inspect(s)["parking"]["phase"] == "parked")
    initial = inspect(s)["counts"]["reused"]
    for label, key, engine in [
        ("PDFium", "Pdfium", "PDFium"),
        ("Tinymist", "Interactive", "Tinymist"),
        ("PDFium", "Pdfium", "PDFium"),
        ("Tinymist partial", "InteractivePartial", "Tinymist"),
        ("PDFium", "Pdfium", "PDFium"),
    ]:
        s.button(label)
        s.renderer(engine)
        for _ in range(8):
            now = inspect(s)
            assert s.focused("Settings") and not now["focused"]
            assert now["parking"]["source"] and now["parking"]["explorer"]
            assert now["owner"] == owner["owner"] and now["window"] == owner["window"]
            assert now["renderer"] == key and now["preview"]["renderer"] == engine
            assert now["preview"]["painted"] and now["preview"]["count"] == 3
            assert bool(now["token"]) == (engine == "Tinymist")
            if parent is not None:
                other = inspect(s, parent["window"])
                assert other["window"] != now["window"] and not other["focused"]
                assert other["owner"] == parent["owner"] and other["renderer"] == key
            time.sleep(.05)
        assert s.source() == PREVIEW_SOURCE
        if parent is not None:
            def parent_ready():
                state = inspect(s, parent["window"])
                return state["preview"]["painted"] and state["preview"]["renderer"] == engine
            wait_for(f"inactive parent also using {engine}", parent_ready)
    assert now["counts"]["reused"] > initial
    s.key("cmd+w")
    assert inspect(s)["focused"] and inspect(s)["parking"]["phase"] == "engaged"
    print("PASS inactive_preview window", owner["window"], "renderers current, retained frames",
          now["counts"]["reused"] - initial, flush=True)


def inactive(opts):
    with workspace("inactive-root.typ", PREVIEW_SOURCE, opts, profile=PROFILE,
                   files={"inactive-secondary.typ": PREVIEW_SOURCE}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        render_inactive(s)
        root = inspect(s)
        s.key("cmd+shift+n")
        assert inspect(s)["window"] != root["window"] and not inspect(s, root["window"])["focused"]
        s.post("open", str(s.path.with_name("inactive-secondary.typ")))
        s.renderer("PDFium")
        render_inactive(s, root)
        s.key("cmd+shift+w")
        wait_for("root restored", lambda: s.focused(s.path.name))
        assert inspect(s)["window"] == root["window"] and inspect(s)["owner"] == root["owner"]
        assert s.source() == PREVIEW_SOURCE
        assert len(s.post("windows")["windows"]) == 1
    print("PASS secondary retirement, root activation and document identity", flush=True)


if __name__ == "__main__":
    args = configure(argparse.ArgumentParser())
    parking(args)
    inactive(args)
