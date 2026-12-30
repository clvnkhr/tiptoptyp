"""Real hover, dismissal and thumbnail pixels without sending global events."""
import argparse
import time
from assets import pdf_fixture
from document import ROOT, configure, workspace, wait_for
from explorer import target
from project_hints import PLAY
from scenes import region
from window_alignment import PROFILE, pixels

ICON = (ROOT / "assets/icons/tiptoptyp-256.png").read_bytes()
PREFS = {**PROFILE, "hover_delay_ms": 130}


def tree(s, name):
    h = target(s, name)
    assert h, name
    s.post("hover", h["x"], h["y"])


def source(s, name, caret=False):
    pos = s.source().index(name) + 1
    s.select(pos)
    if caret:
        s.key("cmd+shift+k")
    else:
        p = s.post("ime")
        s.post("hover", p["x"], p["y"] + p["height"] / 2)


def check(s, name, kind, opts, label=""):
    wait_for(name, lambda: s.post("tooltip")["card"], 4)
    report = s.post("tooltip")
    card = report["card"]
    assert card["title"] == name and card["kind"] == kind, report
    x, y, w, h = report["box"]
    if label:
        snap = s.post("snapshot")
        if opts.capture:
            print("Capture", label, snap["path"], flush=True)
        pic = region(pixels(opts.binary, snap), [x + 6, y + 6, w - 12, h - 12])
        if kind == "Image":
            assert w == h == 268
            assert sum(pic[i+2] > 210 and pic[i] < 145 for i in range(0, len(pic), 4)) > 3000
        else:
            assert kind == "PDF" and w == 432 and h == 222
            assert sum(pic[i] < 95 for i in range(0, len(pic), 4)) > 600
            assert sum(pic[i] > 245 for i in range(0, len(pic), 4)) > 300000
    s.post("hover", x + w/2, y + h/2)
    assert s.post("tooltip")["card"] == card
    s.key("escape")
    assert not s.post("tooltip")["card"]
    return card["token"]


def no_thumbnail(s):
    time.sleep(.25)
    report = s.post("tooltip")
    assert not report["pending"] and (report["card"] or {}).get("kind") not in ("Image", "PDF"), report


def playground(opts):
    # Installed preview projects live below .tiptoptyp. The metadata inside
    # the project (including paths reached via aliases) must stay private.
    pdf = "fig β.pdf"
    files = {PLAY + pdf: pdf_fixture(), PLAY + "icon.png": ICON,
             PLAY + ".tiptoptyp/hidden.png": ICON, PLAY + "nested/.git/secret.png": ICON}
    src = ('= Figures\n#image("fig β.pdf")\n#image("icon.png", width: 24pt)\n'
           '#let unused() = (image("alias.png"), image("other.png"))\n')
    with workspace(PLAY + "Figures.typ", src, opts, files, PREFS, symlinks={
            PLAY + "alias.png": PLAY + ".tiptoptyp/hidden.png",
            PLAY + "other.png": PLAY + "nested/.git/secret.png"}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        for name, kind in [(pdf, "PDF"), ("icon.png", "Image")]:
            tree(s, name)
            wait_for("playground thumbnail", lambda: s.post("tooltip")["card"], 4)
            row = target(s, name)
            token = s.post("tooltip")["card"]["token"]
            for dx in (-0.43, 0, 0.43):
                s.post("hover", row["x"] + row["width"] * dx, row["y"])
            time.sleep(.2)
            assert check(s, name, kind, opts, "Playground " + kind) == token
            source(s, name)
            check(s, name, kind, opts)
        for private in ("alias.png", "other.png"):
            source(s, private)
            assert s.post("tooltip")["pending"]
            no_thumbnail(s)
        tree(s, pdf)
        wait_for("PDF before drag", lambda: s.post("tooltip")["card"])
        row = target(s, pdf)
        assert s.post("drag-files", row["x"], row["y"])["accepted"]
        no_thumbnail(s)
        s.post("drag-files", "cancel")
        tree(s, pdf)
        check(s, pdf, "PDF", opts)
        assert s.source() == src and s.path.read_text() == src
        print("PASS playground PDF and image previews persist across the row, source literals work, private targets stay hidden and hover recovers", flush=True)


def run(opts):
    playground(opts)
    src = '= Assets\n#figure(image(width: 40pt, "a.png"))\n#image("b.pdf")\n'
    files = {"a.png": ICON, "b.pdf": pdf_fixture(), "c.png": b"Broken"}
    with workspace("Main.typ", src, opts, files, PREFS) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        baseline = s.post("state")
        tree(s, "a.png")
        assert s.post("tooltip")["pending"]
        tree(s, "b.pdf")
        check(s, "b.pdf", "PDF", opts, "Explorer PDF")
        tree(s, "a.png")
        old = check(s, "a.png", "Image", opts, "Explorer image")
        tree(s, "c.png")
        check(s, "c.png", "Unavailable", opts)
        source(s, "a.png")
        selection = s.selection()
        assert check(s, "a.png", "Image", opts, "Typst image") > old
        assert s.selection() == selection
        source(s, "b.pdf")
        check(s, "b.pdf", "PDF", opts)
        source(s, "image", True)
        check(s, "a.png", "Image", opts)
        assert s.source() == src
        after = s.post("state")
        assert after["owner"] == baseline["owner"]
        assert after["chrome"]["tabs"] == baseline["chrome"]["tabs"]
        assert after["chrome"]["preview_owner"] == baseline["chrome"]["preview_owner"]
        assert after["documentPreview"]["page"] == baseline["documentPreview"]["page"]
        print("PASS Explorer and Typst image, PDF, keyboard preview, invalid image, pixels and ownership", flush=True)
        for event in [("resize", 1100, 650), ("window", "deactivate")]:
            tree(s, "a.png")
            wait_for("image", lambda: s.post("tooltip")["card"])
            s.post(*event)
            assert not s.post("tooltip")["card"]
            if event[0] == "window":
                s.post("window", "activate")
        tree(s, "a.png")
        s.post("hover", 3, 75)
        no_thumbnail(s)
        source(s, "a.png")
        s.post("open", str(s.path.parent / "b.pdf"))
        no_thumbnail(s)
        s.key("cmd+w")
        source(s, "a.png")
        s.post("text", "X")
        no_thumbnail(s)
        s.key("cmd+z")
        assert s.source() == src
        print("PASS hover cancellation on departure, switching tabs and editing", flush=True)

    tex = (r"\documentclass{article}" "\n" r"\usepackage{graphicx,pdfpages}" "\n"
           r"\begin{document}" "\n" r"\includegraphics[width=1cm]{chart}" "\n"
           r"\includepdf[pages=1]{paper.pdf}" "\n" r"\end{document}" "\n")
    with workspace("chart.tex", tex, opts, {"chart.png": ICON, "paper.pdf": pdf_fixture()}, PREFS) as s:
        s.renderer("PDFium")
        source(s, "chart}")
        check(s, "chart.png", "Image", opts, "TeX image")
        source(s, "paper.pdf")
        check(s, "paper.pdf", "PDF", opts, "TeX PDF")
        (s.path.parent / "chart.jpg").write_bytes(ICON)
        source(s, "chart}")
        no_thumbnail(s)
        print("PASS extensionless graphics, included PDF and ambiguous TeX matches", flush=True)

    with workspace("project/Denied.typ", '#image("link.png")\n#image("../other.png")', opts,
                   {"other.png": ICON}, profile=PREFS) as s:
        (s.path.parent / "link.png").symlink_to(ROOT / "assets/icons/tiptoptyp-256.png")
        for ref in ("link.png", "../other.png"):
            source(s, ref)
            no_thumbnail(s)
        with s.path.with_name("large.png").open("wb") as f:
            f.write(ICON)
            f.truncate(32 * 1024 * 1024 + 1)
        wait_for("oversize image", lambda: target(s, "large.png"))
        tree(s, "large.png")
        check(s, "large.png", "Unavailable", opts)
        print("PASS outside-workspace symlink, traversal and oversized inputs rejected", flush=True)


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
