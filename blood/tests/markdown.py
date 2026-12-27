"""Run the Markdown journey in an isolated window using its original inputs."""
import argparse
import json
import subprocess
import sys
from pathlib import Path

from document import ROOT, configure, workspace, wait_for

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_markdown_journeys import CUSTOM_PREAMBLE, IMAGE, SOURCE

DEFAULT = (ROOT / "src/compiler/markdown.typ").read_text()
EDITED = SOURCE.replace("A distinctive default phrase", "An unsaved Markdown change")


def setting(s):
    path = s.path.parents[1] / "prefs/app.ron"
    return json.loads(json.loads(path.read_text())["tiptoptyp.settings.v1"]).get("markdown_preamble", DEFAULT)


def area(s):
    s.key("cmd+,")
    wait_for("settings", lambda: s.focused("Settings"))
    s.post("text", "Markdown preamble")
    s.button("settings.markdown.preamble")
    assert s.post("windows")["windows"][0]["responder"] == "settings.markdown.preamble"
    return s.controls()["settings.markdown.preamble"]


def preview(s, before=0):
    rendered = s.post("wait", "preview", 30000)["preview"]
    assert rendered["renderer"] == "PDFium" and rendered["painted"] and rendered["count"] == 1, rendered
    assert rendered["admissions"] > before
    state = s.post("state")["chrome"]
    assert state["tabs"][0]["owner"] == state["preview_owner"] == state["pdf"]["owner"]
    assert len(state["tabs"]) == 1 and Path(state["tabs"][0]["path"]).samefile(s.path)
    assert s.path.read_text() == SOURCE
    return rendered["admissions"]


def export(s, dest, previous=None, custom=False):
    s.button("build.preview")
    assert s.post("wait", "export", 30000)["exported"]
    data = dest.read_bytes()
    assert data.startswith(b"%PDF-") and data != previous
    text = " ".join(subprocess.check_output(["pdftotext", dest, "-"], text=True, timeout=10).split())
    assert "An unsaved Markdown change" in text and "Markdown preview fixture" in text
    assert ("Custom preamble marker" in text) == custom and ("**" in text) == custom
    if not custom:
        images = subprocess.check_output(["pdfimages", "-list", dest], text=True, timeout=10)
        assert any(row.split()[2:5] == ["image", "9", "7"] for row in images.splitlines())
    count = preview(s)
    report = s.post("state")["chrome"]["pdf"]
    assert report["state"] == "Saved" and not report["pending"] and report["revision"] == s.post("geometry")["revision"]
    assert s.source() == EDITED
    return data, count


def main():
    opts = configure(argparse.ArgumentParser())
    with workspace("docs/journey.md", SOURCE, opts, files={"docs/assets/chart.png": IMAGE},
                   profile={"ltex": {"enabled": False}, "auto_save": False}) as s:
        dest = s.path.with_suffix(".pdf")
        initial = preview(s)
        assert not dest.exists()
        s.replace(EDITED)
        preview(s, initial)
        assert not dest.exists()
        if opts.capture:
            s.snapshot("Markdown, PDFium and local chart")
        first, count = export(s, dest)
        box = area(s)
        if opts.capture:
            s.snapshot("Markdown preamble")
        s.post("wheel", 0, 600, box["x"], box["y"])
        s.key("cmd+a")
        s.key("cmd+c")
        assert s.post("clipboard")["clipboard"] == DEFAULT
        s.post("paste", "#let render-markdown(body) = [")
        s.key("cmd+w")
        assert setting(s) == DEFAULT and s.post("state")["chrome"]["pdf"]["state"] == "Saved"
        assert s.post("wait", "preview", 30000)["preview"]["admissions"] == count
        area(s)
        s.key("cmd+a")
        s.post("paste", CUSTOM_PREAMBLE)
        wait_for("custom preamble", lambda: setting(s) == CUSTOM_PREAMBLE)
        s.key("cmd+w")
        preview(s, count)
        assert dest.read_bytes() == first and s.post("state")["chrome"]["pdf"]["state"] == "Stale"
        custom, count = export(s, dest, first, custom=True)
        area(s)
        s.button("settings.markdown.reset")
        wait_for("default preamble", lambda: setting(s) == DEFAULT)
        s.key("cmd+w")
        preview(s, count)
        assert dest.read_bytes() == custom
        export(s, dest, custom)
        s.restore()
        print("PASS Markdown PDFium, unsaved source, relative image, default, incomplete, custom and reset preambles")


if __name__ == "__main__":
    main()
