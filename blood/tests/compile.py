"""Exercise real tool selection, private preview inputs and explicit PDF output."""

from pathlib import Path
import subprocess
import tempfile
import sys
import shutil

ROOT = Path(__file__).resolve().parents[2]
BINARY = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "blood/out/tiptoptyp-dev"


def run(*args, expected=0):
    result = subprocess.run([BINARY, *args], timeout=180, capture_output=True, text=True)
    assert result.returncode == expected, (result.returncode, result.stderr, result.stdout)
    return result.stderr


def main():
    run("--check-runtime")
    run("--check-toolchain")
    with tempfile.TemporaryDirectory(prefix="tiptoptyp build ") as work, tempfile.TemporaryDirectory() as other:
        folder = Path(work)
        (folder / "part.typ").write_text("= A Typst inclusion\n")
        (folder / "part.tex").write_text("A TeX inclusion\n")
        inputs = {
            "typ": ('#include "part.typ"\n$ x^2 $\n', "A Typst inclusion"),
            "tex": (r"\documentclass{article}\begin{document}\input{part}\end{document}", "A TeX inclusion"),
            "md": ("# Markdown inclusion\n\nA **strong** word.", "Markdown inclusion"),
        }
        for extension, (source, expected) in inputs.items():
            doc = folder / f"draft.{extension}"
            doc.write_text(source)
            target = folder / f"result {extension}.pdf"
            run("--compile", doc, target)
            pdf = target.read_bytes()
            assert pdf.startswith(b"%PDF-") and b"%%EOF" in pdf
            if shutil.which("pdftotext"):
                text = subprocess.check_output(["pdftotext", target, "-"], text=True)
                assert expected in text, text[:200]
            assert doc.read_text() == source and not doc.with_suffix(".pdf").exists()
            run("--compile", doc, target, expected=2)
            assert target.read_bytes() == pdf
            print(f"PASS {extension} compile and existing output protection")
        child = folder / "chapter.tex"
        main = folder / "root.tex"
        main.write_text("% !TeX root=chapter.tex\n")
        alias = folder / "alias.tex"
        outside = Path(other) / "elsewhere.tex"
        outside.write_text("Outside the workspace")
        alias.symlink_to(outside)
        out = folder / "invalid.pdf"
        for directive, message in [
            ("root = root.tex", "Cycle"),
            ("root = ../outside.tex", "open project"),
            ("root = .git/notes.tex", "Git data"),
            ("root = missing.tex", "Cannot load"),
            ("root = alias.tex", "open project"),
            ("TS-program = pdflatex -shell-escape", "unsupported"),
            ("options = -shell-escape", "disabled"),
        ]:
            child.write_text(f"% !TeX {directive}\n")
            error = run("--compile", child, out, expected=1)
            assert message in error and not out.exists(), (directive, error)
        print("PASS magic root cycles, project confinement, missing files and forbidden overrides")
        bad = folder / "bad.typ"
        bad.write_text("#let =\n")
        target = folder / "bad.pdf"
        run("--compile", bad, target, expected=1)
        assert not target.exists()
        print("PASS compiler failure does not publish")


if __name__ == "__main__":
    main()
