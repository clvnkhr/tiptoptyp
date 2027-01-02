"""Exercise print preparation without looking for or submitting to any real printer."""
import argparse
import shutil
import subprocess

from document import configure, workspace, wait_for


def save(s, path):
    wait_for("print destination", lambda: s.focused("Save as"))
    s.key("cmd+a")
    s.post("text", str(path))
    s.button("Save")
    wait_for("PDF copy", path.exists)
    assert path.read_bytes().startswith(b"%PDF-")


def main():
    opts = configure(argparse.ArgumentParser())
    with workspace("print.typ", "= Original\n", opts) as s:
        typst = "Tinymist" if opts.interactive else "PDFium"
        s.renderer(typst)
        s.key("cmd+p")
        wait_for("isolated PDF destination", lambda: s.focused("Save as"))
        assert "Print" not in s.controls()
        if opts.capture:
            s.snapshot("isolated print destination")
        s.key("escape")
        wait_for("return to source", lambda: s.focused("print.typ"))
        assert not s.path.with_suffix(".pdf").exists()
        s.replace("= Edited draft\n#pagebreak()\nSecond page\n")
        s.trigger("file.print_pdf")
        copy = s.path.parent / "print copy.pdf"
        save(s, copy)
        if shutil.which("pdftotext"):
            text = subprocess.check_output(["pdftotext", copy, "-"], text=True)
            assert "Second page" in text and "Edited draft" in text and "Original" not in text, text
        assert s.path.read_text() == "= Original\n"
        s.renderer(typst)
        raw = copy.read_bytes()
        s.post("open", str(copy))
        s.renderer("PDFium")
        assert s.post("state")["preview"]["count"] == 2
        s.key("cmd+p")
        exact = s.path.parent / "second copy.pdf"
        save(s, exact)
        assert exact.read_bytes() == raw
        s.key("cmd+w")
        s.restore()
        s.post("open", str(copy))
        s.trigger("tabs.previous")
        wait_for("saved source", lambda: s.focused("print.typ"))
        s.key("cmd+w")
        s.renderer("PDFium")
        assert len(s.post("state")["chrome"]["tabs"]) == 1
        s.trigger("file.export_pdf")
        wait_for("standalone export", lambda: s.focused("Save as"))
        exported = s.path.parent / "exported.pdf"
        s.key("cmd+a")
        s.post("text", str(exported))
        s.button("Save")
        assert s.post("wait", "export", 10000)["exported"]
        assert exported.read_bytes() == raw
        print("PASS print cancellation, edited source, two pages, byte-exact print copy and standalone PDF export", flush=True)

    source = "\\documentclass{article}\n\\begin{document}\nOriginal\n\\end{document}\n"
    with workspace("Letter.tex", source, opts, profile={"auto_save": False}) as s:
        s.renderer("PDFium")
        s.replace(source.replace("Original", "Unpublished draft\\newpage More text"))
        s.key("cmd+p")
        copy = s.path.parent / "Letter copy.pdf"
        save(s, copy)
        assert s.path.read_text() == source
        s.restore()
        s.post("open", str(copy))
        s.renderer("PDFium")
        assert s.post("state")["preview"]["count"] == 2
        print("PASS TeX print uses both pages of the unsaved draft", flush=True)


if __name__ == "__main__":
    main()
