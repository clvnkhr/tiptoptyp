"""Relocate an actual signed build and exercise it outside the checkout."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
from tempfile import TemporaryDirectory

from document import configure, opened
from writing import findings


def check_signature(app):
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "--deep", app], check=True)


def run(opts):
    app = opts.binary.parents[2]
    assert app.suffix == ".app" and (app / "Contents/MacOS/ttt") == opts.binary
    check_signature(app)
    with TemporaryDirectory(prefix="ttt standalone é ") as tmp:
        folder = Path(tmp).resolve()
        target = folder / "A relocated app.app"
        shutil.copytree(app, target, symlinks=True)
        exe = target / "Contents/MacOS/ttt"
        resources = target / "Contents/Resources"
        info = plistlib.loads((target / "Contents/Info.plist").read_bytes())
        assert info["TTTStandalone"] and info["CFBundleExecutable"] == exe.name
        assert info["CFBundleAlternateNames"] == ["ttt"]
        declared = {ext: item["CFBundleTypeRole"] for item in info["CFBundleDocumentTypes"]
                    for ext in item["CFBundleTypeExtensions"] if item["LSHandlerRank"] == "Alternate"}
        for ext in "typ tex txt md markdown json toml yaml yml xml html css js ts rs py sh bib".split():
            assert declared[ext] == "Editor"
        for ext in "pdf png jpg jpeg gif webp bmp ico tif tiff".split():
            assert declared[ext] == "Viewer"
        assert not any(p.name.startswith(".") or p.is_symlink() for p in resources.rglob("*"))
        assert not (resources / "blood/out").exists() and not (resources / "assets/liquid").exists()
        opts.binary = exe
        home = folder / "Home"
        home.mkdir()
        data = folder / "prefs"
        data.mkdir()
        project = folder / "Notes"
        project.mkdir()
        def launch(*args, fail=False):
            p = subprocess.run([exe, *args], cwd=folder, text=True, capture_output=True, timeout=90)
            assert bool(p.returncode) == fail, (args, p.stdout[:500], p.stderr[:500])
            return p.stdout + p.stderr
        os.environ.clear()
        os.environ.update(PATH="/usr/bin:/bin:/usr/sbin:/sbin", HOME=str(home), CFFIXED_USER_HOME=str(home),
                          JAVA_HOME="/unavailable", JAVACMD="/unavailable/bin/java", LC_ALL="en_US.UTF-8")
        for _ in range(2):
            assert "PDFium ok" in launch("--check-runtime")
            catalog = launch("--check-toolchain")
            tools = dict(line.split(None, 1) for line in catalog.splitlines())
            for tool in "typst tinymist texlab tectonic badness tex-fmt".split():
                expected = resources / "toolchain/bin" / f"{tool}-aarch64-apple-darwin"
                assert expected.samefile(tools[tool]), (expected, tools[tool])
        print("PASS relocated signature, file associations, repeat preflight and six private tools", flush=True)
        for ext, text in (("typ", "= Local typesetting\n\nA document.\n"), ("md", "# Title\n\nA **word**.\n")):
            source = project / ("Doc." + ext)
            source.write_text(text)
            out = source.with_suffix("." + ext + ".pdf")
            launch("compile", "--data-dir", data, source, out)
            assert out.read_bytes().startswith(b"%PDF")
        print("PASS Typst and Markdown to real PDFs from a clean home", flush=True)
        source = project / "Portable.typ"
        source.write_text("This are a simple result.\n")
        marker = data / "helpers/ltex-19-arm64.ready"
        assert not marker.exists()
        for interactive in (False, True):
            prefs = {"ltex": {"enabled": True}, "auto_save": False}
            (data / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(prefs)}))
            opts.interactive = interactive
            with opened(source, opts, folder) as s:
                s.renderer("Tinymist" if interactive else "PDFium")
                result = s.post("wait", "writing", 60000)
                assert result["ltex"] and any("LTeX+" in r["group"] for r in result["issues"]), result
                assert s.post("writing")["writing"]["server"] == "ready"
                assert marker.is_file()
                if not interactive:
                    stamp = marker.stat().st_mtime_ns
                else:
                    assert marker.stat().st_mtime_ns == stamp
                if opts.capture:
                    s.snapshot("portable")
        print("PASS both Metal previews and bundled LTeX+ with private Java on first use and relaunch", flush=True)
        settings = {"ltex": {"enabled": False}, "english_grammar": True}
        (data / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(settings)}))
        source.write_text("This sentnce repeats the the word.\n\n")
        with opened(source, opts, folder) as s:
            assert any("sentnce" in r["label"] for _, r in findings(s))
        assert not (resources / "blood/out").exists()
        check_signature(target)
        print("PASS Harper in the packaged Node runtime and unchanged bundle signature", flush=True)

        # Corrupt only the disposable copy. Check both a same-size change and
        # a missing executable on a host that also has developer tools.
        file = resources / "blood/resources/snippets.json"
        original = file.read_bytes()
        file.write_bytes(b"!" + original[1:])
        assert "checksum mismatch blood/resources/snippets.json" in launch("--check-runtime", fail=True)
        file.write_bytes(original)
        tools = resources / "toolchain/bin"
        (tools / "typst-aarch64-apple-darwin").rename(tools / "typst-disabled")
        assert "typst unavailable" in launch("--check-toolchain", fail=True)
        assert "missing or damaged resource toolchain/bin/typst" in launch("--check-runtime", fail=True)
        print("PASS missing tool and altered resource rejected without fallback to the host", flush=True)
    check_signature(app)


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
