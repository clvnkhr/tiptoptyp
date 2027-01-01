"""Finite TeX builds and bibliography helpers in disposable projects."""
import argparse
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fixtures/tex-biber"
LIBRARY = (FIXTURE / "library.bib").read_text()
BIBTEX = r"""\documentclass{article}
\begin{document}
Citation~\cite{lovelace}.
\bibliographystyle{plain}
\bibliography{library}
\end{document}
"""
BIBER = (FIXTURE / "main.tex").read_text()
SERVICES = {"texlab_enabled": False, "lint": False, "only_cached": True, "formatter": "disabled"}
DIRECT = r"""\documentclass{article}
\begin{document}
\section{Origin}\label{first}
Reference \ref{first}.
\end{document}
"""


def text(path):
    assert path.read_bytes().startswith(b"%PDF-")
    return subprocess.check_output(["pdftotext", path, "-"], text=True)


def compile_fixture(opts, engine, source, prefs, check=None):
    with tempfile.TemporaryDirectory(prefix="ttt TeX profile ") as base:
        run = Path(base).resolve()
        project, settings = run / "project", run / "prefs"
        project.mkdir()
        settings.mkdir()
        driver = {**SERVICES, "build_engine": engine, **prefs}
        if check:
            check(run, driver, False)
        (settings / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps({"tex": driver})}))
        main = project / "main.draft.tex"
        library = project / "library.bib"
        main.write_text(source)
        library.write_text(LIBRARY)
        target = run / "output.pdf"
        job = subprocess.run([opts.binary, "compile", "--data-dir", settings, main, target],
                             capture_output=True, text=True, timeout=150,
                             env={**os.environ, "PAR_GLOBAL_TMPDIR": opts.cache})
        assert job.returncode == 0, (engine, job.returncode, job.stderr[-1400:], job.stdout[-300:])
        visible = text(target)
        if source == DIRECT:
            assert "Reference 1." in visible, visible
        else:
            assert "Lovelace" in visible and "1843" in visible and "Engine" in visible and "?" not in visible, visible
        assert set(project.iterdir()) == {main, library}, list(project.iterdir())
        assert main.read_text() == source and library.read_text() == LIBRARY
        if check:
            check(run, driver, True)


def literal(run, driver, finished):
    marker = "input with '$HOME' %S ; literal"
    for tool in ["latexmk", "bibtex"]:
        path = run / f"my '{tool}' 100%"
        received = run / f"{tool}-invocation"
        if finished:
            assert received.is_file(), received.name
            words = received.read_text().splitlines()
            assert words[0] == "private run" and not words[1].startswith(str(run / "project")), words
            if tool == "bibtex":
                assert words[2] == marker, words
            else:
                assert words[2] == "-norc" and "-quiet" in words[2:] and "-recorder" not in words, words
            continue
        shift = "shift" if tool == "bibtex" else ""
        resolved = shlex.quote(shutil.which(tool))
        path.write_text(f"""#!/bin/sh
set -eu
printf '%s\\n' "$IDENTITY" "$PWD" "$@" > {shlex.quote(str(received))}
{shift}
exec {resolved} "$@"
""")
        path.chmod(0o700)
        driver[tool] = {"executable": str(path), "arguments": shlex.quote(marker) if tool == "bibtex" else "-quiet"}
    if not finished:
        driver["system_command"] = {"environment": json.dumps({"IDENTITY": "private run"}), "argv": "-recorder"}


def custom_biber(run, driver, finished):
    receipt = run / "biber-invocation"
    if finished:
        if driver["build_engine"] != "tectonic":
            assert receipt.is_file() and receipt.read_text() == "en_GB"
        return
    # Keep the actual binary in its installation for Tectonic package
    # matching. Verify custom argument delivery separately under latexmk.
    if driver["build_engine"] == "tectonic":
        driver["biber"] = {"executable": shutil.which("biber"), "arguments": "--sortlocale en_GB"}
        return
    program = run / "custom biber"
    exe = shlex.quote(shutil.which("biber"))
    helper = shlex.quote(str(ROOT / "blood/services/biber.sh"))
    program.write_text(f"""#!/bin/sh
set -eu
test "$1" = "--sortlocale"
printf '%s' "$2" > {shlex.quote(str(receipt))}
exec /bin/sh {helper} {shlex.quote(str(run))} {exe} "$@"
""")
    program.chmod(0o700)
    driver["biber"] = {"executable": str(program), "arguments": "--sortlocale en_GB"}


def recovery(opts):
    # Deliberately break PAR startup. Check a second failure cannot start a
    # third process or replace a project-owned style file.
    for mode in ("recover", "repeat", "project", "chain", "custom-bundle"):
        with tempfile.TemporaryDirectory(prefix="ttt Biber retry ") as tmp:
            run = Path(tmp).resolve()
            project = run / "project"
            settings = run / "prefs"
            project.mkdir()
            settings.mkdir()
            entry = project / "main.tex"
            entry.write_text(DIRECT)
            style = project / "biblatex.sty"
            style.write_text("local project file")
            receipt = run / "attempts"
            engine = run / "Engine fixture"
            engine.write_text(f"""#!/bin/sh
set -eu
mode={mode}
echo "$PAR_GLOBAL_TMPDIR" >> {shlex.quote(str(receipt))}
cache=no
case "$PAR_GLOBAL_TMPDIR" in */biber-cache) cache=yes;; esac
if [ "$mode" = project ] || [ "$mode" = custom-bundle ] || ( [ "$mode" = chain ] && [ "$cache" = yes ] ); then
    echo 'ERROR - Error: Found biblatex control file version 3.8, expected version 3.11.' >&2
    exit 1
fi
if [ "$cache" = no ] || [ "$mode" = repeat ]; then
    echo "Can't locate PAR.pm in @INC" >&2
    exit 1
fi
while [ "$1" != "--outdir" ]; do shift; done
test -d "$PAR_GLOBAL_TMPDIR"
exec {shlex.quote(shutil.which("pdflatex"))} -interaction=batchmode -no-shell-escape "-output-directory=$2" main.tex
""")
            engine.chmod(0o700)
            config = {"mode": "Custom", "custom_path": str(engine)}
            if mode == "custom-bundle":
                config["command"] = {"argv": "--bundle=other"}
            tex = {**SERVICES, "build_engine": "tectonic", "tectonic": config}
            (settings / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps({"tex": tex})}))
            target = run / "output.pdf"
            job = subprocess.run([opts.binary, "compile", "--data-dir", settings, entry, target],
                                 capture_output=True, text=True, timeout=15,
                                 env={**os.environ, "PAR_GLOBAL_TMPDIR": opts.cache})
            runs = receipt.read_text().splitlines()
            assert runs[0] == opts.cache and len(runs) == (1 if mode in ("project", "custom-bundle") else 2), (mode, runs, job.stderr)
            if len(runs) == 2:
                assert runs[1].endswith("/biber-cache") and not Path(runs[1]).exists(), runs
            if mode == "recover":
                assert job.returncode == 0 and "Origin" in text(target), job.stderr
                def again(n):
                    result = subprocess.run([*job.args[:-1], run / f"output-{n}.pdf"],
                                            capture_output=True, text=True, timeout=15,
                                            env={**os.environ, "PAR_GLOBAL_TMPDIR": opts.cache})
                    assert result.returncode == 0, result.stderr
                    return receipt.read_text().splitlines()
                assert len(again(2)) == 3, "A new process should use the private PAR directory immediately"
                engine.write_text(engine.read_text() + "\n# upgraded\n")
                assert len(again(3)) == 5, "A changed compiler must re-establish the pairing"
                assert len(again(4)) == 6
                assert str(engine) not in (settings / "tectonic-biber.json").read_text()
            else:
                assert job.returncode == 1 and not target.exists(), job.stderr
                assert not (settings / "tectonic-biber.json").exists()
                blocked = "project supplies biblatex.sty" in job.stderr
                assert blocked == (mode in ("project", "chain")), (mode, job.stderr)
            assert style.read_text() == "local project file" and entry.read_text() == DIRECT
    print("PASS private PAR retry, repeated failure, project style protection and custom bundle", flush=True)


def remembered_package(opts):
    # A minimal TeX Live tree with a known BCF mismatch, independent of
    # which version of Biber happens to be on the machine running the test.
    with tempfile.TemporaryDirectory(prefix="ttt remembered package ") as tmp:
        root = Path(tmp).resolve()
        style = root / "texmf-dist/tex/latex/biblatex/biblatex.sty"
        biber = root / "bin/arch/biber"
        project, prefs = root / "project", root / "prefs"
        for directory in (style.parent, biber.parent, project, prefs):
            directory.mkdir(parents=True)
        style.write_text(r"\def\blx@bcfversion{3.11}")
        biber.write_text("#!/bin/sh\nexit 1\n")
        biber.chmod(0o700)
        main = project / "main.tex"
        main.write_text(DIRECT)
        log, engine = root / "runs", root / "compiler"
        engine.write_text(f"""#!/bin/sh
set -eu
if [ -f biblatex.sty ]; then
  echo paired >> {shlex.quote(str(log))}
else
  echo default >> {shlex.quote(str(log))}
  echo 'Found biblatex control file version 3.8, expected version 3.11.' >&2
  exit 1
fi
while [ "$1" != "--outdir" ]; do shift; done
exec {shlex.quote(shutil.which('pdflatex'))} -interaction=batchmode -no-shell-escape "-output-directory=$2" main.tex
""")
        engine.chmod(0o700)
        tex = {**SERVICES, "build_engine": "tectonic",
               "tectonic": {"mode": "Custom", "custom_path": str(engine)},
               "biber": {"executable": str(biber)}}
        (prefs / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps({"tex": tex})}))
        for i, expected in enumerate((["default", "paired"], ["paired"], ["default", "paired"], ["paired"])):
            if i == 2:
                biber.write_text(biber.read_text() + "# tool update\n")
            log.write_text("")
            result = subprocess.run([opts.binary, "compile", "--data-dir", prefs, main, root / f"{i}.pdf"],
                                    capture_output=True, text=True, timeout=15)
            assert result.returncode == 0 and log.read_text().splitlines() == expected, (result.stderr, log.read_text())
            assert list(project.iterdir()) == [main]
    print("PASS remembered Tectonic package across launches and Biber replacement", flush=True)


def reported_failure(opts):
    with tempfile.TemporaryDirectory(prefix="ttt failed tool ") as tmp:
        run = Path(tmp).resolve()
        project = run / "project"
        settings = run / "prefs"
        project.mkdir()
        settings.mkdir()
        entry = project / "main.draft.tex"
        entry.write_text(DIRECT)
        target = run / "output.pdf"
        engine = run / "Tool fixture"
        engine.write_text("""#!/bin/sh
set -eu
while [ "$1" != --outdir ]; do shift; done
echo '[0] INFO - This is Biber 2.20
[1] ERROR - Cannot find library.bib
[2] WARN - Skipping title' >"$2/main.draft.blg"
echo 'warning: main.draft.tex:2: real warning
error: the external tool exited with an error code; its stdout was:
======
======
error: its stderr was:
======
======
error: the external tool exited with error code 255' >&2
exit 1
""")
        engine.chmod(0o700)
        config = {"mode": "Custom", "custom_path": str(engine)}
        tex = {**SERVICES, "build_engine": "tectonic", "tectonic": config}
        (settings / "app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps({"tex": tex})}))
        job = subprocess.run([opts.binary, "compile", "--data-dir", settings, entry, target],
                             capture_output=True, text=True, timeout=15)
        assert job.returncode == 1 and not target.exists(), job
        assert job.stderr.splitlines()[1:] == [
            "Biber · Cannot find library.bib (exit 255)", "warning: Biber · Skipping title",
            "warning: main.draft.tex:2: real warning"], job.stderr
        assert list(project.iterdir()) == [entry] and entry.read_text() == DIRECT
    print("PASS Tectonic .blg error, warnings and exit code with empty stdout and stderr", flush=True)


def builds(opts):
    if not opts.only or opts.only == "retry":
        recovery(opts)
        remembered_package(opts)
        reported_failure(opts)
    if not opts.only or opts.only == "direct":
        compile_fixture(opts, "pdf-latex", DIRECT, {"build_driver": "direct"})
        print("PASS two direct passes resolve references", flush=True)
    if not opts.only or opts.only == "custom":
        compile_fixture(opts, "pdf-latex", BIBTEX, {}, literal)
        print("PASS custom latexmk and BibTeX executables, literal arguments and environment", flush=True)
    if not opts.only or opts.only == "tectonic":
        compile_fixture(opts, "tectonic", BIBER, {}, custom_biber)
        print("PASS cached Tectonic with custom Biber", flush=True)
    for engine in ["pdf-latex", "xe-latex", "lua-latex"]:
        if opts.only and opts.only != engine:
            continue
        for name, source in [("BibTeX", BIBTEX), ("Biber", BIBER)]:
            compile_fixture(opts, engine, source, {}, custom_biber if name == "Biber" else None)
            print("PASS", engine, name, "rendered citation, private outputs and unchanged source", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/tiptoptyp-dev")
    parser.add_argument("--only", choices=["retry", "direct", "custom", "tectonic", "pdf-latex", "xe-latex", "lua-latex"])
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    with tempfile.TemporaryDirectory(prefix="ttt-biber-") as temp:
        args.cache = temp
        builds(args)
