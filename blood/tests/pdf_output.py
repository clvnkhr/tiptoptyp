"""Exercise the title bar and verify the file, separately from preview rendering."""
import argparse
import subprocess
import sys
from document import ROOT, configure, workspace, wait_for

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_journeys import PREVIEW_SOURCE

EDITED = PREVIEW_SOURCE.replace("Black text on white paper.", "A changed paragraph awaiting PDF export.")
RECOVERED = PREVIEW_SOURCE.replace("Black text on white paper.", "Recovered after a deliberate syntax error.")


def receipt(s, state):
    data = s.post("state")["chrome"]
    pdf = data["pdf"]
    assert pdf["state"] == state and not pdf["pending"], (state, pdf, data["status"])
    assert pdf["owner"] == data["preview_owner"]
    if state == "Saved":
        assert pdf["revision"] > 0
    return pdf["revision"]


def edition(dest):
    data = dest.read_bytes()
    assert data.startswith(b"%PDF-")
    return data, dest.stat().st_mtime_ns


def save(s, dest, phrase):
    assert s.post("wait", "export", 30000)["exported"]
    receipt(s, "Saved")
    text = subprocess.check_output(["pdftotext", dest, "-"], timeout=10, text=True)
    assert phrase in " ".join(text.split()), text
    return edition(dest)


def export_while_viewing_image(opts, renderer):
    icon = (ROOT / "assets/icons/tiptoptyp-256.png").read_bytes()
    with workspace("Pinned.typ", PREVIEW_SOURCE, opts, files={"icon.png": icon},
                   profile={"auto_save": False, "ltex": {"enabled": False}}) as s:
        s.renderer(renderer)
        s.trigger("tabs.use_for_preview")
        source = s.post("state")["owner"]
        s.post("open", str(s.path.with_name("icon.png")))
        s.renderer("Image")
        state = s.post("state")
        assert state["owner"] != source and state["chrome"]["preview_owner"] == source
        s.button("build.compile")
        dest = s.path.with_suffix(".pdf")
        first = save(s, dest, "Black text on white paper.")
        assert s.post("wait", "export", 5000)["exported"] and edition(dest) == first
        s.renderer("Image")
        assert s.post("state")["owner"] == state["owner"]
        assert not s.path.with_name("icon.pdf").exists()
        assert s.path.with_name("icon.png").read_bytes() == icon
    print("PASS", renderer, "pinned source PDF, active image and repeated wait without republishing")


def publication_modes(opts):
    """Check the same document lifecycle with each renderer and PDF compiler."""
    from tex_builds import SERVICES

    modes = [
        ("typ", "--interactive", "Typst"),
        ("typ", "--partial", "Typst"),
        ("typ", "--pdfium", "Typst"),
        ("md", "--pdfium", "Typst"),
        ("tex", "tectonic", "tectonic"),
        ("tex", "pdf-latex", "pdfTeX"),
        ("tex", "xe-latex", "XeTeX"),
        ("tex", "lua-latex", "LuaTeX"),
    ]
    for ext, mode, compiler in modes:
        prefs = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}
        source = "Initial manuscript\n"
        if ext == "tex":
            prefs["tex"] = {**SERVICES, "build_engine": mode}
            source = "\\documentclass{article}\n\\begin{document}Initial manuscript\\end{document}\n"
        viewer = mode if ext == "typ" else "--pdfium"
        renderer = "PDFium" if viewer == "--pdfium" else "Tinymist"
        with workspace("Thesis." + ext, source, opts, profile=prefs, extra=(viewer,)) as s:
            dest = s.path.with_suffix(".pdf")
            s.renderer(renderer)
            assert not dest.exists()
            receipt(s, "Unverified")
            s.button("build.options")
            assert s.controls()["menu.item.build.compile"]["hint"] == "Save Thesis.pdf"
            if opts.capture:
                s.snapshot(f"{ext} {mode} preview only")
            s.button("menu.item.build.compile")
            first = save(s, dest, "Initial manuscript")
            s.renderer(renderer)
            s.button("build.toggle_automatic_compilation")
            assert s.post("state")["chrome"]["paused"]
            s.replace(source.replace("Initial", "Revised"))
            receipt(s, "Stale")
            before = s.post("geometry")["admissions"]
            s.button("build.options")
            if opts.capture:
                s.snapshot(f"{ext} {mode} paused")
            s.button("menu.item.build.refresh_preview")
            pages = s.post("wait", "preview", 30000)["preview"]
            assert pages["painted"] and pages["renderer"] == renderer and pages["admissions"] > before, pages
            assert s.post("state")["chrome"]["paused"]
            assert edition(dest) == first
            receipt(s, "Stale")
            s.key("cmd+r")
            second = save(s, dest, "Revised manuscript")
            assert second[0] != first[0] and s.path.read_text() == source
            # Derive the actual compiler from the PDF. A menu caption alone
            # would miss a fallback to the wrong TeX engine.
            info = subprocess.check_output(["pdfinfo", dest], timeout=10, text=True)
            signatures = [line for line in info.splitlines() if line.startswith(("Creator:", "Producer:"))]
            assert any(compiler in line for line in signatures), (mode, signatures)
            s.restore()
        print("PASS", ext, mode, compiler, "private preview, menu save, paused refresh, stale PDF and Cmd+R", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--all-engines", action="store_true", help="check publication in all Typst, Markdown and TeX modes")
    opts = configure(parser)
    if opts.all_engines:
        return publication_modes(opts)
    renderer = "Tinymist" if opts.interactive else "PDFium"
    action = "build.compile"
    with workspace("journey.typ", PREVIEW_SOURCE, opts, profile={"auto_save": False, "ltex": {"enabled": False}}) as s:
        dest = s.path.with_suffix(".pdf")
        s.key("cmd+alt+p")
        s.renderer(renderer)
        assert s.post("state")["preview"]["count"] == 3
        assert not dest.exists()
        receipt(s, "Unverified")
        assert {"build.compile", "build.options"} <= s.controls().keys()
        s.button("build.options")
        assert s.controls()["menu.item.build.compile"]["hint"] == "Save journey.pdf"
        assert {"menu.item.file.export_pdf", "menu.item.build.refresh_preview"} <= s.controls().keys()
        if opts.capture:
            s.snapshot("Preview only")
        s.key("escape")
        s.button(action)
        first = save(s, dest, "Black text on white paper.")
        s.renderer(renderer)
        assert edition(dest) == first
        if opts.capture:
            s.snapshot("Saved PDF")
        s.replace(EDITED)
        receipt(s, "Stale")
        s.renderer(renderer)
        s.button("build.toggle_automatic_compilation")
        chrome = s.post("state")["chrome"]
        assert chrome["paused"] and chrome["mark"] == "Paused" and chrome["caption"] == "Preview paused", chrome
        current = s.post("geometry")["admissions"]
        s.button("build.options")
        assert s.controls()["menu.item.build.toggle_automatic_compilation"]["hint"].startswith("Resume")
        if opts.capture:
            s.snapshot("Paused and stale")
        s.button("menu.item.build.refresh_preview")
        # A zoom texture for an earlier render cannot satisfy either wait.
        pages = s.post("wait", "preview", 20000)["preview"]
        assert pages["renderer"] == renderer and pages["painted"] and pages["admissions"] > current
        assert (pages["renderer_id"] > 0) == opts.interactive and pages["revision"] > 1
        assert s.post("wait", "preview", 5000)["preview"]["generation"] == pages["generation"]
        chrome = s.post("state")["chrome"]
        assert pages["owner"] == chrome["preview_owner"]
        assert chrome["paused"] and chrome["mark"] == "Current" and chrome["caption"] == "Preview ready", chrome
        s.button("build.options")
        s.button("menu.item.build.toggle_automatic_compilation")
        assert not s.post("state")["chrome"]["paused"]
        s.renderer(renderer)
        receipt(s, "Stale")
        assert edition(dest) == first
        s.key("cmd+r")
        second = save(s, dest, "A changed paragraph awaiting PDF export.")
        assert second[0] != first[0]
        second_revision = receipt(s, "Saved")
        s.replace("#let broken = {\n")
        s.button(action)
        wait_for("failed PDF write", lambda: s.post("state")["chrome"]["pdf"]["state"] == "Failed", 30)
        assert receipt(s, "Failed") == second_revision and edition(dest) == second
        if opts.capture:
            s.snapshot("Failed PDF")
        s.replace(RECOVERED)
        receipt(s, "Stale")
        s.button(action)
        final = save(s, dest, "Recovered after a deliberate syntax error.")
        assert final[0] != second[0] and s.path.read_text() == PREVIEW_SOURCE
        s.renderer(renderer)
        s.key("cmd+,")
        s.post("text", "Typst renderer")
        s.button("PDFium" if opts.interactive else "Tinymist partial")
        s.key("cmd+w")
        s.renderer("PDFium" if opts.interactive else "Tinymist")
        receipt(s, "Saved")
        assert edition(dest) == final
        s.restore()
    print("PASS", renderer, "PDF receipt, stale on edit, private preview, failure, recovery, renderer switch")
    export_while_viewing_image(opts, renderer)


if __name__ == "__main__":
    main()
