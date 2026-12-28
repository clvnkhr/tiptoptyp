"""Preview-only rest, dependency ownership and waking actual editor services."""
import argparse
import time
from document import configure, workspace, wait_for
from terminal import run, start, terminal
from toolbar import change

PAGES = "= Preview\n\nAn independent pane.\n\n#pagebreak()\n\n= Last page\n"
PROFILE = {"auto_save": False, "preview_reading_mode": True, "ltex": {"enabled": False},
           "english_grammar": True, "floating_status": {"hold_seconds": 20}}


def state(s):
    return s.post("reading")["reading"]


def expire(s, ticket):
    return s.post("reading", "expire", ticket)["reading"]


def waiting(s):
    wait_for("one preview deadline", lambda: state(s)["phase"] == "Waiting")
    current = state(s)
    assert current["ticket"] > 0 and current["ms"] == 3600000
    return current


def asleep(s, interactive):
    data = state(s)
    assert data["phase"] == "Reading" and data["ticket"] == 0 and data["sourceRows"] == 0, data
    assert data["servers"] == (["tinymist"] if interactive else []) and not data["writing"], data
    assert data["owner"]["interactive"] == interactive and "source" not in s.controls()
    wait_for("painted while still reading", lambda: s.post("state")["preview"]["painted"])
    assert state(s)["phase"] == "Reading"


def resume(s):
    s.trigger("view.split")
    wait_for("editor services resume", lambda: state(s)["phase"] == "Editing" and state(s)["sourceRows"] > 0
             and "tinymist" in state(s)["servers"])
    assert "source" in s.controls()


def time_test(opts):
    with workspace("OneHour.typ", PAGES, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.trigger("view.preview")
        pending = waiting(s)
        started = time.monotonic()
        print("Waiting for the one-shot preview timer", time.asctime(time.gmtime()), flush=True)
        time.sleep(pending["ms"]/1000 - 12)
        assert waiting(s)["ticket"] == pending["ticket"]
        time.sleep(16)
        asleep(s, opts.interactive)
        resume(s)
        print(f"PASS real one-hour preview-only expiry and wake after {time.monotonic()-started:.1f}s", flush=True)


def run_test(opts):
    interactive = opts.interactive
    renderer = "Tinymist" if interactive else "PDFium"
    with workspace("Reading.typ", PAGES, opts, {"second.typ": "= Another document"}, PROFILE) as s:
        start(s, opts)
        run(s, "echo ready-in-reading")
        s.post("await", "ready-in-reading", 4000)
        wait_for("terminal rendered", lambda: state(s)["terminalSurface"])
        s.trigger("view.activity")
        assert not terminal(s)["visible"]
        wait_for("active writing checks", lambda: state(s)["writing"])
        s.select(3, 4)
        initial = state(s)
        assert initial["phase"] == "Editing" and initial["sourceRows"] > 0 and "tinymist" in initial["servers"]
        s.trigger("view.preview")
        first = waiting(s)
        assert first["owner"]["source"] == first["owner"]["preview"]
        s.trigger("preview.popout")
        wait_for("visible source cancels the timer", lambda: state(s)["phase"] == "Editing")
        assert expire(s, first["ticket"])["phase"] == "Editing"
        s.post("preview-window", "close")
        pending = waiting(s)
        assert pending["ticket"] != first["ticket"]
        assert expire(s, first["ticket"])["ticket"] == pending["ticket"]
        s.renderer(renderer)
        ticket = pending["ticket"]
        assert expire(s, ticket)["phase"] == "Reading"
        asleep(s, interactive)
        assert not state(s)["terminalSurface"] and terminal(s)["count"] == 1
        assert expire(s, ticket)["phase"] == "Reading"
        inventory = {r["row"]["label"]: r["state"] for r in s.post("panel")["rows"]}
        assert inventory["Reading mode"] == "Idle" and inventory["Harper"] == "Inactive"
        if opts.capture:
            s.snapshot("reading")
        floating = s.post("status")["status"]["floating"]
        if floating:
            top = s.controls()["panel.header"]["y"] - s.controls()["panel.header"]["height"]/2
            assert all(y+h <= top for _,y,_,h in (f["bounds"] for f in floating))
        s.trigger("preview.next_page")
        wait_for("page navigation while reading", lambda: s.post("state")["preview"]["page"] == 2)
        s.trigger("workspace.refresh")
        s.renderer(renderer)
        asleep(s, interactive)
        resume(s)
        assert s.source() == PAGES and s.selection() == [3, 4]
        wait_for("Harper resumed", lambda: state(s)["writing"])
        s.button("panel.terminal")
        run(s, "echo awake-again")
        s.post("await", "awake-again", 4000)
        wait_for("terminal surface restored", lambda: state(s)["terminalSurface"])
        print("PASS detached preview, stale and duplicate expiry, source release, navigation, Activity, live terminal and writing wake", flush=True)

        s.trigger("tabs.use_for_preview")
        s.trigger("view.preview")
        old = waiting(s)
        s.post("open", str(s.path.parent / "second.typ"))
        wait_for("new tab", lambda: s.focused("second.typ"))
        pin = waiting(s)
        assert pin["owner"]["source"] != old["owner"]["source"] and pin["owner"]["preview"] == old["owner"]["preview"]
        assert expire(s, old["ticket"])["phase"] == "Waiting"
        s.trigger("preview.unpin")
        direct = waiting(s)
        assert pin["ticket"] != direct["ticket"] and direct["owner"]["preview"] == pin["owner"]["source"]
        s.renderer(renderer)
        expire(s, direct["ticket"])
        asleep(s, interactive)
        change(s, "Reading mode", "preview_reading_mode", False)
        assert state(s)["phase"] == "Editing" and "tinymist" in state(s)["servers"]
        change(s, "Reading mode", "preview_reading_mode", True)
        newest = waiting(s)
        assert newest["ticket"] != direct["ticket"]
        (s.path.parent / "second.typ").write_text("= External edit")
        wait_for("updated source", lambda: s.source() == "= External edit")
        assert expire(s, newest["ticket"])["phase"] == "Waiting"
        assert state(s)["owner"]["source"] != newest["owner"]["source"]
        resume(s)
        assert s.path.read_text() == PAGES
        print("PASS active source change under pin, unpin, disabled preference, new deadline and external revision", flush=True)


def latex(opts):
    source = "\\documentclass{article}\n\\begin{document}\nHello.\n\\end{document}\n"
    with workspace("Reading.tex", source, opts, profile={**PROFILE, "english_grammar": False}) as s:
        s.renderer("PDFium")
        assert {"texlab", "badness"} <= set(state(s)["servers"])
        s.trigger("view.preview")
        s.renderer("PDFium")
        expire(s, waiting(s)["ticket"])
        asleep(s, False)
        s.trigger("view.code")
        wait_for("TeX helpers", lambda: {"texlab", "badness"} <= set(state(s)["servers"]))
        assert state(s)["phase"] == "Editing" and s.source() == source
        print("PASS TeX PDF survives suspension and both editor services resume", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--one-hour", action="store_true")
    opts = configure(parser)
    if opts.one_hour:
        time_test(opts)
    else:
        run_test(opts)
        if not opts.interactive:
            latex(opts)
