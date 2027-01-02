"""Relocate an actual signed build and exercise it outside the checkout."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import shlex
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from document import configure, opened, wait_for
from overleaf_bridge import check as check_webkit

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from deployment import MINIMUM, check
from desktop_ui_image_journeys import image_fixture
from mac_tools import PINS


def check_signature(app):
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "--deep", app], check=True)


def check_apple_model(exe, cpu, status):
    # Inspect each slice separately. A strong framework dependency would prevent
    # launching even with AI switched off on a pre-26 system.
    image = exe.read_bytes()
    assert b"TTT_APPLE_FIXTURE_" not in image and b"TTT_AI_FIXTURE_PORT" not in image
    commands = subprocess.check_output(["/usr/bin/otool", "-arch", cpu, "-l", exe], text=True)
    model = [c for c in commands.split("Load command ") if "/FoundationModels.framework/" in c]
    if not model:
        assert status == "unsupported", status
    else:
        assert cpu == "arm64" and len(model) == 1 and "cmd LC_LOAD_WEAK_DYLIB" in model[0]
        assert status in {"ready", "ineligible", "older", "disabled", "preparing", "unavailable"}, status
    print("PASS packaged Apple model availability and backward compatibility", cpu, status, flush=True)


def check_pins(resources, triple, cpu, tools_by_name):
    assert json.loads((resources / "blood/mac-tools.json").read_bytes()) == PINS
    assert (resources / "toolchain/pdfium-notices/licenses/pdfium.txt").is_file()
    assert (resources / "blood/services/ltex-lazy-19.0.0.jar").is_file()
    tools = resources / "toolchain"
    assert b"toolchain/licenses/blood" in (resources / "THIRD_PARTY_NOTICES").read_bytes()
    record = (tools / "provenance/blood.txt").read_text().splitlines()
    release = dict(line.split("=", 1) for line in record)["version"]
    source = Path(__file__).resolve().parents[1] / "notices" / f"blood-{release}"
    for name in ("LICENSE", "THIRD-PARTY-NOTICES.md", "UNICODE-LICENSE.txt"):
        assert (tools / "licenses/blood" / name).read_bytes() == (source / name).read_bytes()
    rows = [line.split() for line in (tools / "manifest.tsv").read_text().splitlines()
            if line and not line.startswith("#")]
    for name, pin in PINS.items():
        provenance = (tools / "provenance" / f"{name}-{triple}.txt").read_text()
        assert pin[cpu]["sha256"] in provenance
        if name == "pdfium":
            continue
        text = subprocess.check_output([tools_by_name[name], "--version"], text=True).strip()
        assert text == name + " " + pin["version"], text
        row, = [r for r in rows if r[:2] == [name, triple]]
        assert row[3] == pin["version"] and row[5] == pin[cpu]["sha256"]
    print("PASS bundled releases, version labels, helper provenance and notices", cpu, flush=True)


def run(opts, cpu):
    print("Test architecture", cpu, flush=True)
    triple = "aarch64-apple-darwin" if cpu == "arm64" else "x86_64-apple-darwin"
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
        assert "TTTPreviewBuild" not in info
        dev = info.get("TTTDevelopmentBuild")
        if dev:
            assert len(dev) == 12 and set(dev) <= set("0123456789abcdef")
            assert info["CFBundleName"] == info["CFBundleDisplayName"] == "Tiptoptyp Dev"
            assert info["CFBundleIdentifier"] == "io.github.clvnkhr.tiptoptyp.blood.dev"
        else:
            assert info["CFBundleName"] == "Tiptoptyp"
            assert info["CFBundleIdentifier"] == "io.github.clvnkhr.tiptoptyp.blood"
        assert info["CFBundleAlternateNames"] == ["ttt"]
        assert info["LSMinimumSystemVersion"] == MINIMUM
        check(exe, cpu, exact=True)
        payloads = resources / "toolchain" / triple
        catalog = json.loads((payloads / "tools.json").read_bytes())
        assert set(catalog) == {"typst", "tinymist", "texlab", "tectonic", "badness", "tex-fmt", "libpdfium.dylib"}
        assert all(not file.stat().st_mode & 0o111 for file in payloads.iterdir())
        assert not (resources / "toolchain/bin").exists()
        assert not list(resources.rglob("node_modules")) and not list(resources.rglob("*.mjs"))
        assert (resources / "src/overleaf_bridge.js").is_file()
        assert "WebKit.framework" in subprocess.check_output(["/usr/bin/otool", "-L", exe], text=True)
        declared = {ext: item["CFBundleTypeRole"] for item in info["CFBundleDocumentTypes"]
                    for ext in item["CFBundleTypeExtensions"] if item["LSHandlerRank"] == "Alternate"}
        for ext in "typ tex txt md markdown json toml yaml yml xml html css js ts rs py sh bib".split():
            assert declared[ext] == "Editor"
        for ext in "pdf png jpg jpeg gif webp bmp ico tif tiff".split():
            assert declared[ext] == "Viewer"
        assert not any(p.name.startswith(".") or p.is_symlink() for p in resources.rglob("*"))
        assert not (resources / "blood/out").exists() and not (resources / "assets/liquid").exists()
        subprocess.run(["/usr/bin/lipo", exe, "-verify_arch", cpu], check=True)
        program = folder / "test-arch"
        program.write_text(f'#!/bin/sh\nexec /usr/bin/arch -{cpu} {shlex.quote(str(exe))} "$@"\n')
        program.chmod(0o700)
        opts.binary = program
        home = folder / "Home"
        home.mkdir()
        data = folder / "prefs"
        data.mkdir()
        project = folder / "Notes"
        project.mkdir()
        def launch(*args, fail=False):
            p = subprocess.run([program, *args], cwd=folder, text=True, capture_output=True, timeout=90)
            assert bool(p.returncode) == fail, (args, p.stdout[:500], p.stderr[:500])
            return p.stdout + p.stderr
        os.environ.clear()
        os.environ.update(PATH="/usr/bin:/bin:/usr/sbin:/sbin", HOME=str(home), CFFIXED_USER_HOME=str(home),
                          JAVA_HOME="/unavailable", JAVACMD="/unavailable/bin/java", LC_ALL="en_US.UTF-8")
        status = subprocess.check_output([program, "--check-apple-model"], cwd=folder, timeout=15, text=True)
        check_apple_model(exe, cpu, status.strip())
        if opts.system_git:
            # Exercise Apple's actual launcher without a checkout, Homebrew
            # PATH or inherited repository. Never contact a remote.
            os.environ.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0",
                              GIT_CEILING_DIRECTORIES=str(folder))
            subprocess.run(["/usr/bin/git", "init", "--quiet", "--initial-branch=local"], cwd=project, check=True)
            private = folder / "custom bin"
            private.mkdir()
            shim = private / "git"
            shim.write_text("#!/bin/sh\necho 'Custom Git selected' >&2\nexit 11\n")
            shim.chmod(0o700)
            custom = dict(os.environ, PATH=f"{private}:{os.environ['PATH']}")
            reply = subprocess.run([program, "--git-worker"], cwd=project, env=custom, check=True, timeout=25,
                                   input=json.dumps({"workspace": str(project), "action": "status", "active": ""}),
                                   text=True, capture_output=True)
            assert json.loads(reply.stdout)["error"] == "Custom Git selected", reply.stdout[:400]
        provenance = (resources / "toolchain/provenance/blood.txt").read_text()
        pin = dict(line.split("=", 1) for line in provenance.splitlines())["version"]
        version = f"tiptoptyp {info['CFBundleShortVersionString']} · Blood {pin}"
        assert launch("--version").strip() == version + (f" · Dev {dev}" if dev else "")
        cache = home / "Library/Caches/tiptoptyp-Blood-tools"
        assert not cache.exists()
        # Inventory and refresh are availability probes, even in a fresh home.
        plain = project / "Readme.txt"
        plain.write_text("Only a text editor.")
        with opened(plain, opts, folder) as s:
            s.key("cmd+,")
            wait_for("Settings", lambda: s.focused("Settings"))
            s.button("Resources")
            s.button("Service status")
            s.button("services.refresh")
            rows = s.post("services")["services"]["tools"]
            ready = {row["id"] for row in rows if row["ready"] and row["source"] == "Bundled"}
            assert set(catalog) - {"libpdfium.dylib"} <= ready, ready
            assert all(row["id"] != "node" for row in rows)
            s.key("escape")
            s.key("cmd+w")
        assert not cache.exists(), list(cache.glob("*/*"))
        print("PASS service checks and refresh left the tool cache empty", flush=True)
        # A real cold compile prepares just the requested compiler. Two
        # concurrent users must never see a partially written executable.
        sample = project / "Cold.typ"
        sample.write_text("= Cold")
        children = [subprocess.Popen([program, "compile", "--data-dir", data, sample, project / f"cold{i}.pdf"],
                                     cwd=folder) for i in range(2)]
        assert [p.wait(timeout=60) for p in children] == [0, 0]
        def expanded():
            return {file.name for file in cache.glob("*/*")}
        assert expanded() == {"typst"}, expanded()
        drawing = project / "First.png"
        drawing.write_bytes(image_fixture())
        with opened(drawing, opts, folder) as s:
            s.renderer("Image")
        assert expanded() == {"typst"}, expanded()
        (data / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps({"ltex": {"enabled": False}})}))
        with opened(sample, argparse.Namespace(**(vars(opts) | {"interactive": True})), folder) as s:
            s.renderer("Tinymist")
        assert expanded() == {"typst", "tinymist"}, expanded()
        print("PASS command-line export, images and Tinymist kept PDFium compressed", flush=True)
        assert "PDFium ok" in launch("--check-runtime")
        assert expanded() == {"typst", "tinymist", "libpdfium.dylib"}, expanded()
        tools = dict(line.split(None, 1) for line in launch("--check-toolchain").splitlines())
        assert expanded() == set(catalog)
        installed = {}
        for name, record in catalog.items():
            binary = cache / record["sha256"] / name
            assert binary.stat().st_size == record["size"] and binary.stat().st_mode & 0o777 == 0o500
            assert hashlib.sha256(binary.read_bytes()).hexdigest() == record["sha256"]
            check(binary, cpu)
            if name in tools:
                assert binary.samefile(tools[name])
            installed[name] = binary
        check_pins(resources, triple, cpu, tools)
        previous = {name: binary.stat().st_ino for name, binary in installed.items()}
        assert "PDFium ok" in launch("--check-runtime")
        launch("--check-toolchain")
        assert previous == {name: binary.stat().st_ino for name, binary in installed.items()}
        bad = installed["tex-fmt"]
        bad.chmod(0o700)
        with bad.open("r+b") as stream:
            stream.write(b"!")
        bad.chmod(0o500)
        victim = project / "unrelated"
        victim.write_bytes(b"unchanged")
        installed["badness"].unlink()
        installed["badness"].symlink_to(victim)
        launch("--check-toolchain")
        assert victim.read_bytes() == b"unchanged"
        for name in ("tex-fmt", "badness"):
            assert not installed[name].is_symlink()
            assert hashlib.sha256(installed[name].read_bytes()).hexdigest() == catalog[name]["sha256"]
        print("PASS cold concurrent compile, lazy PDFium, reuse, tamper and symlink recovery", flush=True)
        check_webkit(program)
        for ext, text in (("typ", "= Local typesetting\n\nA document.\n"), ("md", "# Title\n\nA **word**.\n")):
            source = project / ("Doc." + ext)
            source.write_text(text)
            out = source.with_suffix("." + ext + ".pdf")
            launch("compile", "--data-dir", data, source, out)
            assert out.read_bytes().startswith(b"%PDF")
        print("PASS Typst and Markdown to real PDFs from a clean home", flush=True)
        source = project / "Portable.typ"
        source.write_text("This are a simple result.\n")
        script = project / "Reader.py"
        script.write_text("from pathlib import Path\n\ndef read_log(path: str):\n    return Path(path).read_text('utf-8')\n")
        marker = data / f"helpers/ltex-19-{cpu}.ready"
        assert not marker.exists()
        for interactive in (False, True):
            prefs = {"ltex": {"enabled": True}, "auto_save": False}
            (data / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(prefs)}))
            opts.interactive = interactive
            with opened(source, opts, folder) as s:
                s.renderer("Tinymist" if interactive else "PDFium")
                if opts.system_git:
                    git = s.post("wait", "git", 25000)["git"]
                    assert not git["error"] and git["branch"] == "local", git
                    print("PASS packaged system Git and custom executable precedence", cpu, flush=True)
                result = s.post("wait", "writing", 60000)
                assert result["ltex"] and any("LTeX+" in r["group"] for r in result["issues"]), result
                assert s.post("writing")["writing"]["server"] == "ready"
                assert marker.is_file()
                s.trigger("application.about")
                title = f"tiptoptyp · Dev {dev}" if dev else "tiptoptyp"
                wait_for("build name", lambda: any(w["focused"] and w["title"] == title
                                                   for w in s.post("windows")["windows"]))
                s.key("enter")
                wait_for("return from About", lambda: s.focused(source.name))
                if not interactive:
                    stamp = marker.stat().st_mtime_ns
                    runtime = marker.parent / marker.read_text().strip() / "jdk-25.0.5.1+2/bin/java"
                    check(runtime, cpu)
                    check(runtime.parents[1] / "lib/server/libjvm.dylib", cpu)
                else:
                    assert marker.stat().st_mtime_ns == stamp
                if opts.capture:
                    s.snapshot("portable")
                s.post("open", str(script))
                wait_for(script.name, lambda: s.focused(script.name))
                syntax = s.post("editor")
                assert syntax["syntax"] == "Python" and syntax["syntaxLines"] > 0, syntax
                if opts.system_git:
                    git = s.post("wait", "git", 25000)["git"]
                    assert not git["error"] and git["branch"] == "local", git
                if opts.capture:
                    s.snapshot("portable source")
                s.post("finder", str(project / "Doc.typ"))
                assert s.focused("Doc.typ") and len(s.post("windows")["windows"]) == 2
                assert s.source() == (project / "Doc.typ").read_text()
        print("PASS both Metal previews, Python grammar and bundled LTeX+ with private Java on first use and relaunch", flush=True)
        assert not (resources / "blood/out").exists()
        check_signature(target)
        print("PASS packaged WebKit and unchanged bundle signature", flush=True)

        # Corrupt only the disposable copy. Check both a same-size change and
        # a missing executable on a host that also has developer tools.
        for asset in ("snippets", "grammars"):
            name = f"blood/resources/{asset}.json"
            file = resources / name
            original = file.read_bytes()
            file.write_bytes(b"!" + original[1:])
            assert f"checksum mismatch {name}" in launch("--check-runtime", fail=True)
            file.write_bytes(original)
        archive = payloads / "typst.zst"
        installed["typst"].unlink()
        original = archive.read_bytes()
        archive.write_bytes(b"!" + original[1:])
        assert "typst unavailable" in launch("--check-toolchain", fail=True)
        assert not installed["typst"].exists()
        archive.unlink()
        assert "typst unavailable" in launch("--check-toolchain", fail=True)
        assert f"missing or damaged resource toolchain/{triple}/typst.zst" in launch("--check-runtime", fail=True)
        print("PASS missing tool and altered resource rejected without fallback to the host", flush=True)
    check_signature(app)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--universal", action="store_true")
    parser.add_argument("--system-git", action="store_true", help="Test the system Git with installed Apple developer tools")
    options = configure(parser)
    for machine in (("arm64", "x86_64") if options.universal else ("arm64",)):
        run(argparse.Namespace(**vars(options)), machine)
