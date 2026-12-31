"""Inspect service requirements and capture exactly the requested Blood windows."""
import argparse
from pathlib import Path
import re
import struct
import subprocess
import tempfile

from document import ROOT, configure, workspace
from guide import KEYS, pins
from settings_search import owner, search
from window_alignment import PROFILE, frame_check

SOURCE = "= Service status\n\nA selected word.\n"


def page(s):
    state = s.post("services")
    assert state["services"], state
    return state


def inspect(s, label):
    assert search(s, label)["results"] > 0
    s.key("enter")
    assert s.post("settings")["focus"] == "services"
    return page(s)["services"]


def dimensions(path):
    assert path.is_file() and path.stat().st_mode & 0o077 == 0, path
    assert path.parent.resolve(strict=True) == ROOT / ".tiptoptyp/screenshots/blood"
    return struct.unpack(">II", path.read_bytes()[16:24])


def exercise(opts, frames):
    manifest = (ROOT / "blood/package.blood").read_text()
    pins_by_name = dict(re.findall(r'^    (version|toolchain): "([^"]+)"$', manifest, re.MULTILINE))
    expected = f"tiptoptyp {pins_by_name['version']} · Blood {pins_by_name['toolchain']}"
    version = subprocess.check_output([opts.binary, "--version"], text=True).strip()
    assert version == expected or version.startswith(expected + " · "), version
    with workspace("Services.typ", SOURCE, opts, profile=PROFILE,
                   extra=("--ui-theme", "forest-dark" if opts.interactive else "ocean-light")) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(2, 7)
        original = owner(s)
        prior = s.path.parent.joinpath("prefs/app.ron").read_bytes()
        main = s.post("frame")["frame"]
        s.key("cmd+,")
        for target in ("refresh binary status", "ui_screenshots", "project_root", "toolchain_status"):
            data = inspect(s, target)
            assert Path(data["folder"]).samefile(s.path.parent)
            capture = Path(data["capture"])
            assert capture.is_absolute() and capture.resolve() == ROOT / ".tiptoptyp/screenshots/blood"
            s.key("escape")
        s.button("Resources")
        s.button("Service status")
        data = page(s)["services"]
        assert [t["id"] for t in data["tools"]] == KEYS and len(data["states"]) == 6
        assert all(c["state"] == "Ready" for c in data["states"]), data["states"]
        versions = pins()
        for t in data["tools"]:
            if t["id"] in versions:
                assert t["ready"] and t["target"] == versions[t["id"]], t
                assert t["source"] == ("Node.js" if t["id"] == "harper" else "Bundled"), t
        s.button("services.project")
        assert Path(s.post("clipboard")["clipboard"]).samefile(s.path.parent)
        s.button("services.folder")
        assert s.post("clipboard")["clipboard"] == data["capture"]
        live = page(s)["services"]
        s.button("services.refresh")
        assert page(s)["services"]["serial"] != live["serial"]
        s.key("cmd+r")
        assert page(s)["services"]["serial"] > live["serial"]
        settings = s.post("frame")["frame"]
        outputs = set()
        for choice, wanted in (("main", [main]), ("settings", [settings]), ("both", [main, settings])):
            s.button("services.capture." + choice)
            files = page(s)["captures"]
            assert len(files) == len(wanted)
            for name, expected in zip(files, wanted):
                assert name not in outputs
                assert dimensions(Path(name)) == tuple(v * expected["scale"] for v in expected["size"])
                outputs.add(name)
            s.button("services.copies")
            assert s.post("clipboard")["clipboard"] == "\n".join(files)
            assert s.focused("Settings")
        s.key("cmd+shift+f12")
        assert len(page(s)["captures"]) == 1 and page(s)["captures"][0] not in outputs
        assert dimensions(Path(page(s)["captures"][0])) == tuple(v*settings["scale"] for v in settings["size"])
        print("PASS six states, four search links, 14 tools, path copies, both captures and shortcut")
        for label in ("status", "external", "compact"):
            if label == "external":
                s.key("end")
                assert page(s)["limit"] == page(s)["offset"] > 0
            if label == "compact":
                s.post("resize", 360, 280)
                s.key("home")
            if opts.capture:
                frames.append((dict(s.post("snapshot"), label=label), s.post("controls")["controls"], "Service status"))
        s.post("resize", 730, 560)
        s.button("services.guide.tinymist")
        assert s.post("reference")["reference"] == "tinymist"
        s.key("escape")
        assert page(s)["services"]["folder"] == data["folder"]
        s.button("services.path.typst")
        assert s.post("clipboard")["clipboard"] == data["tools"][0]["path"]
        s.button("services.tool.typst")
        assert s.post("tool")["tool"] == "typst"
        s.key("escape")
        s.key("cmd+w")
        assert owner(s) == original and prior == s.path.parent.joinpath("prefs/app.ron").read_bytes()
        print("PASS guide return, exact command link, compact scrolling and source ownership")


def custom(opts):
    config = {**PROFILE, "tex": {"build_enabled": True, "build_engine": "tectonic",
                                "latexmk": {"executable": "/missing/latexmk", "arguments": "-quiet"},
                                "texlab_enabled": False}}
    with workspace("ToolCheck.tex", "% !TeX program = xelatexmk\n\\documentclass{article}\n", opts, profile=config) as s:
        s.key("cmd+,")
        status = inspect(s, "service status")
        services = {c["name"]: c["state"] for c in status["states"]}
        tools = {t["id"]: t for t in status["tools"]}
        assert services["LSP"] == "Disabled" and services["PDF"] == "Missing" and services["Interactive"] == "N/A", services
        assert not tools["latexmk"]["ready"] and tools["latexmk"]["source"] == "Custom"
        assert tools["tex-engine"]["path"].endswith("xelatex")
        s.button("services.guide.tinymist")
        s.post("window", "key", "editor", "cmd+n")
        assert page(s)["services"]["serial"] > status["serial"]
        assert s.post("reference")["reference"] == "tinymist"
        s.key("escape")
        s.key("escape")
        s.key("cmd+w")
    print("PASS live owner refresh preserves the active guide")
    print("PASS TeX directive override, custom missing driver, disabled language service")


def external(opts):
    with tempfile.TemporaryDirectory(prefix="tool override ") as folder:
        binary = Path(folder) / "tex-fmt"
        marker = binary.with_suffix(".ran")
        binary.write_text('#!/bin/sh\ntouch "$0".ran\n')
        binary.chmod(0o700)
        with workspace("External.typ", SOURCE, opts, profile=PROFILE, env={"TIPTOPTYP_TEX_FMT": str(binary)}) as s:
            s.key("cmd+,")
            status = inspect(s, "service status")
            tool = next(t for t in status["tools"] if t["id"] == "tex-fmt")
            assert tool["source"] == "External" and not tool["target"] and Path(tool["path"]).samefile(binary), tool
            assert tool["ready"] and not marker.exists()
            binary.chmod(0o600)
            s.key("cmd+r")
            tool = next(t for t in page(s)["services"]["tools"] if t["id"] == "tex-fmt")
            assert tool["source"] == "Bundled" and tool["target"] == pins()["tex-fmt"] and not marker.exists(), tool
        # A launcher override still wins if it happens to name the pinned
        # binary. Inferring its provenance from a directory prefix is unsafe.
        with workspace("Override.typ", SOURCE, opts, profile=PROFILE, env={"TIPTOPTYP_TEX_FMT": tool["path"]}) as s:
            s.key("cmd+,")
            status = inspect(s, "service status")
            selected = next(t for t in status["tools"] if t["id"] == "tex-fmt")
            assert selected["path"] == tool["path"] and selected["source"] == "External" and not selected["target"]
    print("PASS external tools and fallback reflect launcher resolution without executing an override")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    group = []
    exercise(options, group)
    custom(options)
    external(options)
    if group:
        frame_check(options, group, "services")
