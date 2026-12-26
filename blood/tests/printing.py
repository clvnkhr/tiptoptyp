"""Exercise print preparation without looking for or submitting to any real printer."""
import argparse
import shutil
import subprocess

from document import configure, workspace, wait_for


def save(s, path):
    wait_for("print dialog", lambda: s.focused("Print PDF"))
    assert "Print" not in s.controls()
    s.button("Save as PDF…")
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
        wait_for("Print", lambda: s.focused("Print PDF"))
        if opts.capture:
            s.snapshot("printing")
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
        print("PASS print cancellation, edited source, two pages and byte-exact PDF tab copy", flush=True)


if __name__ == "__main__":
    main()
