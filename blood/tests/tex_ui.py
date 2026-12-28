"""Run the actual TeX renderer and Biber maintenance controls without foreground input."""
import argparse
from pathlib import Path
import shlex
import tempfile
from document import configure, workspace, wait_for
from tex_builds import SERVICES, LIBRARY, BIBER, text


def preview(opts):
    profile = {"tex": {**SERVICES, "build_engine": "tectonic"}, "ltex": {"enabled": False},
               "bibliography": {"format_on_manual_save": False}}
    with tempfile.TemporaryDirectory(prefix="private-par-") as cache:
        with workspace("main.draft.tex", BIBER, opts, files={"library.bib": LIBRARY}, profile=profile,
                       env={"PAR_GLOBAL_TMPDIR": cache}) as s:
            try:
                painted = s.post("wait", "preview", 120000)["preview"]
            except RuntimeError:
                print(s.post("problems")["compiler"][-12:])
                raise
            assert painted["painted"] and painted["renderer"] == "PDFium"
            if opts.capture:
                s.snapshot("Biber and Tectonic")
            s.trigger("tabs.use_for_preview")
            library = s.path.with_name("library.bib")
            s.post("open", str(library))
            wait_for("BibTeX source", lambda: s.focused("library.bib"))
            s.replace(LIBRARY.replace("Analytical Engine", "Pioneering Engine"))
            s.renderer("PDFium")
            s.trigger("build.compile")
            assert s.post("wait", "export", 90000)["exported"]
            pdf = text(s.path.with_suffix(".pdf"))
            assert "Pioneering" in pdf and "Analytical" not in pdf and "Lovelace" in pdf and "?" not in pdf, pdf
            assert library.read_text() == LIBRARY and s.path.read_text() == BIBER
            s.replace(LIBRARY)
            assert not any(p.suffix in (".bbl", ".blg", ".aux", ".bcf", ".sty") for p in s.path.parent.iterdir())
    print("PASS PDFium, Biber package recovery, pinned unsaved bibliography and exported PDF", flush=True)


def failed_launcher(opts):
    with tempfile.TemporaryDirectory(prefix="ttt issue ") as tmp:
        executable = Path(tmp) / "biber"
        executable.write_text("""#!/bin/sh
echo 'usage: lipo' >&2
echo "$0: extracting arm64 binary with lipo failed (wstatus=256)" >&2
exit 255
""")
        executable.chmod(0o700)
        tex = {**SERVICES, "build_engine": "tectonic", "biber": {"executable": str(executable)}}
        profile = {"tex": tex, "ltex": {"enabled": False}}
        with workspace("main.draft.tex", BIBER, opts, files={"library.bib": LIBRARY}, profile=profile,
                       env={"PAR_GLOBAL_TMPDIR": tmp}) as s:
            wait_for("Biber cause", lambda: s.post("problems")["compiler"], 30)
            messages = s.post("problems")["compiler"]
            assert len(messages) == 1 and all(k in messages[0] for k in ("Biber", "lipo", "255", "TeX tools")), messages
            s.trigger("view.problems")
            rows = s.post("panel")["rows"]
            assert [r["row"]["label"] for r in rows if r["source"] == "Compiler"] == messages, rows
            if opts.capture:
                s.snapshot("Biber failure in Problems")
            for pane in ("problems", "activity"):
                s.button("panel." + pane)
                s.button("build.output")
                assert s.menu_open("Compiler output")
                s.key("cmd+c")
                assert "wstatus=256" in s.post("clipboard")["clipboard"]
                if opts.capture and pane == "activity":
                    s.snapshot("Biber compiler output")
                s.key("escape")
                assert not s.menu_open("Compiler output")
            s.key("cmd+5")
            s.replace("\\documentclass{article}\n\\begin{document}Recovered\\end{document}\n")
            s.renderer("PDFium")
            assert not s.post("problems")["compiler"]
            s.trigger("view.problems")
            assert "build.output" not in s.controls()
            s.key("cmd+5")
            assert s.path.read_text() == BIBER
            s.replace(BIBER)
    print("PASS Tectonic Biber cause and exit status, original output from both panels and recovery after editing", flush=True)


def request_reset(s):
    s.key("cmd+shift+p")
    wait_for("Commands", lambda: s.menu_open("Commands"))
    s.post("text", "Clear Biber runtime cache")
    s.key("enter")


def cache_controls(opts):
    with tempfile.TemporaryDirectory(prefix="ttt cache test ") as tmp:
        root = Path(tmp)
        executable = root / "Biber cache fixture"
        start = root / "queried"
        protected = root / "par-0123" / ("cache-" + "a" * 40)
        protected.mkdir(parents=True)
        keep = protected / "keep"
        keep.write_text("retain")
        profile = {"tex": {"biber": {"executable": str(executable)}}}

        def program(inside):
            reported = '"$PAR_GLOBAL_TMPDIR"/par-0123/cache-' + "b" * 40 if inside else shlex.quote(str(protected))
            executable.write_text(f"""#!/bin/sh
set -eu
test "$1" = "--cache"
touch {shlex.quote(str(start))}
folder={reported}
mkdir -p "$folder/inc/lib"
touch "$folder/biber" "$folder/inc/lib/Biber.pm"
printf '%s\\n' "$folder"
""")
            executable.chmod(0o700)

        program(False)
        with workspace("work.txt", "untouched", opts, profile=profile) as s:
            request_reset(s)
            wait_for("approval", lambda: s.focused("Clear Biber"))
            s.button("Cancel")
            assert not start.exists()
            request_reset(s)
            s.button("Clear")
            wait_for("unrelated root refusal", lambda: s.focused("Biber cache unchanged"))
            s.key("enter")
            assert keep.read_text() == "retain" and start.is_file()
            program(True)
            request_reset(s)
            s.button("Clear")
            wait_for("private cache reset", lambda: "Cleared Biber" in s.post("state")["chrome"]["status"])
            assert keep.read_text() == "retain" and s.source() == "untouched"
    print("PASS cancelled cache request, outside-directory rejection and disposable Biber cache reset", flush=True)


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    cache_controls(opts)
    failed_launcher(opts)
    preview(opts)
