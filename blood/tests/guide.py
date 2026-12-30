"""Exercise all local tool references through isolated Blood UI controls."""
import argparse
import json
import re

from document import configure, workspace, ROOT
from settings_search import copy, owner, search
from tools import PROFILE, field, tool, launch
from window_alignment import frame_check
from window_input import click, control

SOURCE = "= Reference\n\nA document with a selection.\n"
KEYS = ["typst", "tinymist", "tectonic", "texlab", "badness", "tex-fmt", "ltex", "harper",
        "tex-engine", "latexmk", "bibtex", "biber", "latexdiff", "texdoc"]


def samples():
    catalog = (ROOT / "blood/guide_catalog.blood").read_text()
    rows = {}
    for key, body in re.findall(r'"([^"]+)"=>\.Some\(GuideContent \{(.*?)\n        \}\),', catalog, re.S):
        rows[key] = [json.loads(item) for item in re.findall(r'syntax:("(?:[^"\\]|\\.)*")', body)]
    assert list(rows) == KEYS and sum(map(len, rows.values())) == 40
    return rows


def pins():
    versions = {}
    for row in (ROOT / "toolchain/manifest.tsv").read_text().splitlines():
        if "apple-darwin" in row:
            name, _, _, version, *_ = row.split()
            assert versions.setdefault(name, version) == version
    services = ROOT / "blood/services"
    pins = json.loads((ROOT / "blood/mac-tools.json").read_bytes())
    for name in ("tex-fmt", "badness"):
        versions[name] = pins[name]["version"]
    versions["harper"] = json.loads((services / "package.json").read_text())["dependencies"]["harper.js"]
    server = (services / "ltex.sh").read_text()
    versions["ltex"] = (re.search(r"/download/([^/]+)/ltex-ls", server)[1] + " / " +
                        re.search(r"^jdk=(.+)$", server, re.M)[1])
    assert set(versions) == set(KEYS[:8])
    return versions


def page(s, key):
    state = s.post("reference")
    assert state["reference"] == key and s.focused("Settings") and not s.post("state")["modal"], state
    if key:
        assert s.post("settings")["focus"] == "reference." + key
    return state


def shot(s, group, name):
    controls = s.post("controls")["controls"]
    heading = "Reference" if any(c["name"] == "reference.select" for c in controls) else ""
    group.append((dict(s.post("snapshot"), label=name), controls, heading))


def exercise(opts, group):
    texts, versions = samples(), pins()
    theme = "ocean-light" if opts.interactive else "forest-dark"
    with workspace("Guide.typ", SOURCE, opts, profile=PROFILE, extra=("--ui-theme", theme)) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(2, 9)
        original = owner(s)
        settings = s.path.parent / "prefs/app.ron"
        initial = settings.read_bytes()
        s.key("cmd+,")
        s.button("Resources")
        s.button("Offline tool references")
        catalog = (ROOT / "blood/guide_catalog.blood").read_text()
        expected = re.findall(r'GuideLink \{ name:"[^"]+",url:"([^"]+)"', catalog)
        links = 0
        for i, key in enumerate(KEYS):
            state = page(s, key)
            assert state["reviewed"] and state["pin"] == versions.get(key, ""), state
            assert state["offset"] == 0 and state["examples"] == len(texts[key])
            if key in ("typst", "texlab", "biber"):
                shot(s, group, key)
            # Exercise section switching, tab focus, actual copy and physical buttons.
            for j, sample in enumerate(texts[key]):
                if j:
                    s.key("tab")
                assert page(s, key)["selected"] == j
                if j:
                    s.key("cmd+c")
                else:
                    click(s, "settings", next(c for c in s.post("controls")["controls"] if c["name"] == "reference.copy"))
                assert page(s, key)["copied"] == j
                assert s.post("clipboard")["clipboard"] == sample
            s.key("end")
            state = page(s, key)
            assert state["offset"] == state["limit"] and state["links"] > 0
            visible = [c for c in s.post("controls")["controls"] if c["name"] == "reference.link"]
            assert len(visible) == state["links"]
            assert not state["requestedURL"]
            for link in visible:
                click(s, "settings", link)
                actual = page(s, key)["requestedURL"]
                assert actual == expected[links] and actual.startswith("https://"), (link, actual, expected[links])
                links += 1
            if key == "ltex":
                shot(s, group, "docs")
            s.key("right")
            assert settings.read_bytes() == initial and owner(s) == original
        assert links == len(expected) == 25 and "https://ltex-plus.github.io/ltex-plus/settings.html" in expected
        page(s, "typst")
        click(s, "settings", control(s, "LTeX+ offline reference"))
        page(s, "ltex")
        for key in ("cmd+f", "cmd+shift+f", "cmd+n"):
            s.key(key)
            page(s, "ltex")
        s.post("text", "ignored")
        s.key("cmd+w")
        page(s, None)
        assert owner(s) == original and settings.read_bytes() == initial
        print("PASS 14 offline references, 40 exact private copies, 25 URL handoffs in isolation, version pins and owner", flush=True)

        search(s, "Biber offline reference")
        s.key("return")
        page(s, "biber")
        s.post("resize", 460, 385)
        shot(s, group, "compact")
        s.button("reference.next")
        page(s, "latexdiff")
        s.button("reference.previous")
        page(s, "biber")
        s.button("reference.command")
        tool(s, "tex.biber")
        s.key("escape")
        s.post("resize", 730, 560)
        search(s, "Harper offline reference")
        s.key("return")
        s.button("reference.command")
        assert s.post("settings")["selected"] == "Harper rules"
        s.key("cmd+w")
        assert owner(s) == original and settings.read_bytes() == initial
        print("PASS direct search, compact navigation, links to command and related preference", flush=True)

        launch(s)
        value = "compile --diagnostic-format short --input message=keep"
        field(s, "arguments", value)
        before = tool(s)
        for close in ("cmd+w", "escape", "reference.command", "reference.back"):
            s.button("tool.reference")
            page(s, "typst")
            s.button("Biber offline reference")
            page(s, "biber")
            s.post("text", "ignored")
            s.key("cmd+s")
            if close.startswith("reference."):
                s.button(close)
            else:
                s.key(close)
            assert tool(s) == before and copy(s) == value
        s.key("escape")
        s.key("cmd+w")
        assert owner(s) == original and settings.read_bytes() == initial
        print("PASS four ways back to the same unsaved tool draft with source and profile untouched", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    frames = []
    exercise(options, frames)
    frame_check(options, frames, "guide")
