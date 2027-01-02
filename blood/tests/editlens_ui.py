"""Drive the actual Blood overlay against deterministic passage replies in a disposable profile."""
import argparse
import sys

from document import configure, workspace, wait_for
from downloads import ready, ask, remove
from sticky import units

MODEL = "editlens-llama-3b-v1"
OWNER = "tiptoptyp.editlens.v1"
PROFILE = dict(auto_save=False, ltex=dict(enabled=False), floating_status_history=False, hover_delay_ms=40)
TEXT = """= Field notes

At six I slid the canoe into the reeds. A heron was standing exactly where I had left my boots.

In an ever-changing world, it is essential to #emph[embrace] the transformative potential of $x^2$ and unlock new opportunities for growth.

By fostering a culture of curiosity, we can chart a course through complexity and build a more resilient future for everyone.

My notebook fell into the lake on the way home. Three pages stuck together and I had to start again.
"""
FAKE = r'''import json, sys, os, re, time
from pathlib import Path
with (Path(sys.argv[-1]).parent / "runs").open("a") as log:
    print(os.getpid(), file=log)
while header := sys.stdin.buffer.readline():
    sys.stdin.buffer.readline()
    req=json.loads(sys.stdin.buffer.read(int(header.split(b":")[1])))
    if req["method"] == "cancel":
        continue
    src=req["params"].encode()
    if b"delay" in src:
        time.sleep(0.45)
    rows=[]
    for m in re.finditer(rb"(?m)^[^\n]{45,}",src):
        part=m.group()
        score=93 if b"ever-changing" in part else 73 if b"curiosity" in part else 13
        rows.append(dict(start=m.start(),end=m.end(),score=score))
    packet=json.dumps(dict(id=req["id"],passages=rows,skipped=0)).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n"%len(packet)+packet)
    sys.stdout.buffer.flush()
'''


def caption(s):
    return s.post("state")["chrome"]["lens"]


def hover(s, word):
    pos = units(s.source()[:s.source().index(word)])
    s.select(pos)
    caret = s.post("ime")
    s.post("hover", caret["x"] + 3, caret["y"] + 7)
    wait_for("passage tooltip", lambda: s.post("tooltip")["card"])
    return s.post("tooltip")["card"]


def exercise(o):
    with workspace("Notes.typ", TEXT, o, profile=PROFILE) as s:
        assert not caption(s)
        s.renderer("Tinymist" if o.interactive else "PDFium")
        s.key("cmd+shift+p")
        wait_for("palette", lambda: s.menu_open("Commands"))
        s.post("text", "slop detector")
        s.key("enter")
        view = ready(s)
        assert not view["lens"]["installed"] and "downloads.editlens" in s.controls(), view
        if o.capture:
            s.snapshot("editlens-setup")
        s.button("downloads.editlens")
        view = ready(s, view["epoch"])
        assert "isolated" in view["lens"]["error"]
        s.key("escape")
        s.key("cmd+w")
        s.trigger("writing.slop")
        assert not caption(s)
        print("PASS optional setup, no implicit downloads, isolated network guard", flush=True)

    if o.setup_only:
        return
    for filename, text, theme in [
        ("Notes.typ", TEXT, "forest-dark"),
        ("Notes.tex", "\\documentclass{article}\n\\begin{document}\n" + TEXT.replace("= Field notes", r"\section{Field notes}").replace("#emph[embrace]", r"\emph{embrace}") + "\\end{document}\n", "ocean-light"),
    ]:
        with workspace(filename, text, o, profile=PROFILE, extra=("--ui-theme", theme)) as s:
            root = s.path.parent / "prefs"
            model = root / "helpers" / MODEL
            model.joinpath("runtime/bin").mkdir(parents=True)
            for marker in ("owner", "ready"):
                (model / marker).write_text(OWNER)
            worker = model / "runtime/bin/python"
            worker.write_text(f"#!{sys.executable}\n" + FAKE)
            worker.chmod(0o700)
            digest = "a" * 64
            tools = root / "tools" / digest
            tools.mkdir(parents=True)
            (tools / "tinymist").write_bytes(b"tool")
            (tools / "custom").write_bytes(b"untouched")
            (tools / "texlab").symlink_to(tools / "custom")
            s.renderer("Tinymist" if o.interactive and filename.endswith(".typ") else "PDFium")
            s.trigger("view.code")
            s.post("resize", 850, 556)
            s.trigger("writing.slop")
            wait_for("two marked passages", lambda: caption(s) == "2 of 4", 15)
            assert "writing.slop" in s.controls() and s.source() == text
            if o.capture:
                s.snapshot("editlens-" + theme)
            card = hover(s, "ever-changing")
            assert "93/100" in card["title"], card
            if o.capture:
                s.snapshot("editlens-tip-" + theme)
            s.key("escape")
            s.button("writing.slop")
            assert not caption(s) and s.post("state")["chrome"]["lens_warm"]
            s.trigger("writing.slop")
            wait_for("warm result", lambda: caption(s) == "2 of 4")
            s.replace("delay " + text)
            wait_for("pending scan", lambda: caption(s) == "Scanning…")
            s.replace("Short.\n")
            wait_for("no stale marks", lambda: caption(s) == "Too short")
            assert len((model.parent / "runs").read_text().splitlines()) == 1
            s.post("setting", "downloads")
            s.key("return")
            view = ready(s)
            assert view["lens"]["warm"] and view["lens"]["installed"], view
            assert {r["name"] for r in view["index"]["items"]} == {MODEL, "tinymist." + digest}
            if o.capture:
                s.snapshot("editlens-resources")
            ask(s, "tinymist." + digest)
            remove(s, "Moved to Trash")
            assert not (tools / "tinymist").exists() and (tools / "custom").read_bytes() == b"untouched"
            ask(s, MODEL)
            remove(s, "Moved to Trash")
            assert not model.exists()
            s.key("escape")
            s.key("cmd+w")
            assert not caption(s) and not s.post("state")["chrome"]["lens_warm"]
            s.restore()
            print("PASS", filename, "score hover, reuse, stale result rejection and managed removal", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--setup-only", action="store_true", help="Run the network-free setup journey on a shipping build")
    exercise(configure(parser))
