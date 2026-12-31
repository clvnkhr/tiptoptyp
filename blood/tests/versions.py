"""Hidden Blood UI, real macOS revisions and private historical builds."""
import argparse
import hashlib
from pathlib import Path
import tempfile

from document import configure, workspace, wait_for, EVIDENCE
from latexdiff import ended

INITIAL = "= Version fixture\nOriginal paragraph.\n"
FIRST = "= Version fixture\nFirst saved paragraph.\n#pagebreak()\nFirst saved appendix.\n"
SECOND = ("= Version fixture\nSecond saved paragraph.\n#pagebreak()\nSecond saved appendix.\n"
          "#pagebreak()\nThird saved page.\n")
PROFILE = {"ltex": {"enabled": False}}


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def write(s, source):
    s.replace(source)
    s.key("cmd+s")
    wait_for("real manual save", lambda: s.path.read_text() == source and not s.post("state")["chrome"]["tabs"][0]["dirty"])


def history(s):
    s.key("cmd+alt+f1")
    assert s.menu_open("File")
    s.button("Revert to…")
    assert s.post("versions")["visible"]
    assert len(s.post("windows")["windows"]) == 1


def choose(s, source, key="older"):
    initial = s.post("versions")
    for i in range(initial["count"] + 1):
        s.button(f"versions.select.{key}")
        s.button(f"versions.choice.{key}.{i}")
        state = s.post("versions")
        assert state["ticket"] > initial["ticket"]
        assert state[key]["selected"] == (i if i < state["count"] else None), state
        if state[key]["digest"] == digest(source):
            return state
    raise AssertionError("missing native revision")


def preview(s, side, pages):
    s.button(f"versions.{side}.pdf")
    wait_for("historical PDF response", lambda: not s.post("versions")["rendering"], 50)
    v = s.post("versions")
    assert v["side"] == int(side == "newer") and not v["failure"], v
    wait_for("painted historical PDF", lambda: s.post("state")["preview"]["painted"])
    p = s.post("state")["preview"]
    assert p["count"] == pages and p["renderer"] == "PDFium", p
    controls = s.controls()
    assert "source" not in controls and "preview" not in controls
    panel, diff, asset = (controls[n] for n in ("versions.panel", "versions.diff", "asset"))
    assert panel["x"]+panel["width"]/2 <= asset["x"]-asset["width"]/2
    for axis, length in (("x", "width"), ("y", "height")):
        assert abs(diff[axis]-panel[axis])*2+diff[length] <= panel[length]
    assert "versions.diff" in s.controls()


def browser(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with workspace("versions.typ", INITIAL, opts, profile=PROFILE) as s:
        owner = s.post("state")["owner"]
        for source in (FIRST, SECOND):
            write(s, source)
        s.trigger("tabs.use_for_preview")

        def current(source, pages):
            wait_for("restored buffer and disk", lambda: not s.post("versions")["visible"]
                     and s.path.read_text() == source == s.source())
            wait_for("live renderer", lambda: s.post("state")["preview"]["count"] == pages, 30)
            s.renderer(renderer)
            state = s.post("state")
            assert state["pane"] == "source" and state["owner"] == owner
            assert len(state["chrome"]["tabs"]) == 1 and not state["chrome"]["tabs"][0]["dirty"]
            assert state["chrome"]["layout"] == "Split" and not state["detached"]
            assert state["preview"]["count"] == pages and not state["assetPreview"]["count"]
            assert s.focused("versions.typ") and "versions.diff" not in s.controls()

        current(SECOND, 3)
        s.key("cmd+2")
        assert s.post("state")["chrome"]["layout"] == "Code"
        history(s)
        assert s.post("state")["chrome"]["layout"] == "Split"
        assert s.post("versions")["count"] >= 2
        choose(s, INITIAL, "newer")
        state = choose(s, FIRST)
        assert state["older"]["restore"] and state["newer"]["restore"]
        s.key("enter")
        assert s.post("versions")["visible"] and s.source() == SECOND
        state = choose(s, SECOND, "newer")
        assert state["older"]["restore"] and not state["newer"]["restore"]
        s.button("versions.diff")
        s.post("text", "must-not-edit")
        s.post("preedit", "测试")
        s.post("commit", "新")
        s.post("paste", "no")
        s.key("cmd+z")
        assert not s.post("ime")["enabled"] and not s.post("ime")["composing"]
        assert s.path.read_text() == SECOND == s.source() and s.post("versions")["ticket"] == state["ticket"]
        preview(s, "older", 2)
        if opts.capture:
            s.snapshot("native revisions")
        preview(s, "newer", 3)
        assert s.path.read_text() == SECOND == s.source()
        s.button("versions.older.restore")
        current(FIRST, 2)
        history(s)
        choose(s, SECOND)
        s.button("versions.older.restore")
        current(SECOND, 3)
        for key in ("escape", "cmd+w", None):
            history(s)
            if key == "escape":
                choose(s, FIRST)
                preview(s, "older", 2)
            if key:
                s.key(key)
            else:
                s.button("versions.close")
            current(SECOND, 3)
        assert not s.path.with_suffix(".pdf").exists()
        trace = (EVIDENCE / "journey-versions.typ.log").read_text()
        assert "ui.preview.bounds" in trace and "ui.asset.bounds" in trace
    print("PASS native saves, docked selectors, read-only diff, PDF side ownership, restore both ways and three exits")


def drafts(opts):
    draft = "= unsaved 😀\n" + "\n".join("Résumé " * 12 for _ in range(200))
    with workspace("draft.typ", INITIAL, opts, profile=PROFILE) as s:
        write(s, FIRST)
        s.replace(draft)
        history(s)
        v = choose(s, INITIAL)
        body = s.controls()["versions.diff"]
        s.post("wheel", 0, .25, body["x"], body["y"])
        partial = s.post("versions")
        assert abs(partial["top"] - v["top"] - .25) < .01 and partial["first"] == v["first"], partial
        assert partial["ticket"] == v["ticket"]
        s.key("pagedown")
        assert s.post("versions")["first"] > 0
        s.key("enter")
        assert s.focused("Restore this version?")
        s.button("Cancel")
        assert s.post("versions")["visible"] and s.path.read_text() == FIRST and s.source() == draft
        s.key("enter")
        s.button("Restore")
        wait_for("restore after confirmation", lambda: s.source() == INITIAL and s.path.read_text() == INITIAL)
        history(s)
        choose(s, FIRST)
        choose(s, draft, "newer")
        s.button("versions.newer.restore")
        wait_for("recovered draft", lambda: s.source() == draft and s.path.read_text() == draft)
        s.replace(SECOND)
        history(s)
        choose(s, FIRST)
        s.path.write_text("other editor")
        s.button("versions.older.restore")
        s.button("Restore")
        assert s.focused("Could not restore")
        s.key("enter")
        assert s.path.read_text() == "other editor" and s.source() == SECOND
        s.key("escape")
        s.path.write_text(SECOND)
        wait_for("matching disk update", lambda: not s.post("state")["chrome"]["tabs"][0]["dirty"])
    print("PASS draft and disk checkpoints, cancelled confirmation, conflict retention and editable recovery")


def projects(opts):
    old = '% !TeX root = "main.tex"\nChapter before.\\newpage Earlier appendix.\n'
    new = '% !TeX root = "main.tex"\nSaved after.\n'
    main = "\\documentclass{article}\n\\begin{document}\n\\input{part}\n\\end{document}\n"
    config = {**PROFILE, "tex": {"build_engine": "pdf-latex", "build_driver": "direct", "formatter": "disabled"}}
    with workspace("part.tex", old, opts, {"main.tex": main}, config) as s:
        write(s, new)
        s.renderer("PDFium")
        history(s)
        choose(s, old)
        preview(s, "older", 2)
        preview(s, "newer", 1)
        s.key("escape")
        s.renderer("PDFium")
        assert s.path.read_text() == new and (s.path.parent / "main.tex").read_text() == main
        assert not list(s.path.parent.glob("*.pdf"))
    with workspace("invalid.typ", "#deliberateUnknown()\n", opts, profile=PROFILE) as s:
        write(s, FIRST)
        history(s)
        s.button("versions.older.pdf")
        wait_for("failed render", lambda: s.post("versions")["failure"])
        assert not s.post("state")["assetPreview"]["count"]
        preview(s, "newer", 2)
        s.key("escape")
        assert s.source() == s.path.read_text() == FIRST
    print("PASS TeX root and historical included file, failed Typst compile and retry")


def cancel(opts):
    with tempfile.TemporaryDirectory(prefix="ttt history test ") as folder:
        tool = Path(folder) / "held typst"
        # This process is selected only for explicit PDF builds. Keep the
        # automatic preview paused while measuring the lifetime of its PID.
        tool.write_text('#!/bin/sh\nprintf "%s" "$$" > history.pid\nexec /bin/sleep 30\n')
        tool.chmod(0o700)
        profile = {**PROFILE, "typst": {"mode": "Custom", "custom_path": str(tool)}}
        with workspace("cancel.typ", INITIAL, opts, profile=profile) as s:
            s.trigger("build.toggle_automatic_compilation")
            assert s.post("state")["chrome"]["paused"]
            write(s, FIRST)
            receipt = s.path.parent / "history.pid"
            for method in ("escape", "reselect", "reload"):
                if receipt.exists():
                    receipt.unlink()
                history(s)
                s.button("versions.older.pdf")
                wait_for("historical worker", lambda: receipt.exists() and receipt.read_text().isdigit())
                pid = int(receipt.read_text())
                assert s.post("versions")["rendering"] and not ended(pid)
                if method == "escape":
                    s.key("escape")
                elif method == "reselect":
                    choose(s, FIRST)
                    assert not s.post("versions")["rendering"] and not s.post("state")["assetPreview"]["count"]
                    s.button("versions.close")
                else:
                    s.path.write_text(SECOND)
                    wait_for("external reload", lambda: s.source() == SECOND)
                wait_for("cancelled worker", lambda: ended(pid))
                assert not s.post("versions")["visible"] and "source" in s.controls()
    print("PASS close, side selection and external change cancel the real worker and release the pane")


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    browser(opts)
    drafts(opts)
    projects(opts)
    cancel(opts)
