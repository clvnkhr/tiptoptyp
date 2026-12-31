"""Exercise document and asset composition in real offscreen Blood UI windows."""
import argparse
from pathlib import Path
from document import workspace, configure, wait_for, ROOT

PAPER = "#set page(width: 190mm, height: 270mm)\n= First\n#pagebreak()\n= Second\n#pagebreak()\n= Third\n"
ICON = (ROOT / "assets/icons/tiptoptyp-256.png").read_bytes()


def report(s):
    return s.post("preview-window", "state")["preview"]


def check_pop(s, renderer, page):
    wait_for("detached page", lambda: report(s)["painted"] and report(s)["page"] == page)
    preview = report(s)
    assert preview["count"] == 3 and preview["renderer"] == renderer, preview
    assert all(window["hidden"] for window in s.post("windows")["windows"])
    return preview


def capture(s, label):
    path = Path(s.post("preview-window", "snapshot")["path"])
    assert path.read_bytes().startswith(b"\x89PNG")
    print("Capture", label, path, flush=True)


def windows(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with workspace("popout.typ", PAPER, opts, files={"icon.png": ICON}) as s:
        s.renderer(renderer)
        owner = s.post("state")["owner"]
        s.trigger("tabs.use_for_preview")
        for n in range(2):
            s.trigger("preview.popout")
            wait_for("separate preview", lambda: s.post("state")["detached"])
            assert len(s.post("windows")["windows"]) == 2
            assert "split.preview" not in s.controls() and "source" in s.controls()
            check_pop(s, renderer, 1)
            s.post("preview-window", "button", "next")
            check_pop(s, renderer, 2)
            s.post("preview-window", "resize", 560, 695)
            check_pop(s, renderer, 2)
            s.post("preview-window", "button", "zoom-in")
            zoom = check_pop(s, renderer, 2)["zoom"]
            assert zoom > 1
            s.post("open", str(s.path.parent / "icon.png"))
            s.renderer("Image")
            check_pop(s, renderer, 2)
            state = s.post("state")
            assert state["detached"] and state["chrome"]["preview_owner"] == owner and state["owner"] != owner
            assert "split.preview" not in s.controls() and "source" not in s.controls()
            if opts.capture and not n:
                s.snapshot("asset")
                capture(s, "popout")
            s.post("preview-window", "button", "previous")
            check_pop(s, renderer, 1)
            assert s.post("state")["preview"]["renderer"] == "Image"
            if n == 0:
                s.post("preview-window", "button", "Dock")
                assert not s.post("state")["detached"]
                s.renderer("Image")
                s.key("cmd+w")
            else:
                s.key("cmd+w")
                check_pop(s, renderer, 1)
                s.post("preview-window", "close")
            s.renderer(renderer)
            state = s.post("state")
            assert len(s.post("windows")["windows"]) == 1 and not state["detached"]
            assert "split.preview" in s.controls() and state["preview"]["zoom"] == zoom
            assert s.source() == PAPER and s.post("state")["owner"] == owner
            s.trigger("preview.fit_width")
    print("PASS detach, resize, zoom, simultaneous image, page controls, redock twice", flush=True)


def documentation(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with workspace("manual.typ", PAPER, opts) as s:
        s.renderer(renderer)
        owner = s.post("state")["owner"]
        s.trigger("preview.next_page")
        wait_for("page 2", lambda: s.post("state")["preview"]["page"] == 2)
        for close in ("escape", "cmd+w"):
            s.trigger("file.texdoc")
            wait_for("TeXdoc search", lambda: s.menu_open("TeX Documentation"))
            s.post("text", "amsmath")
            s.key(close)
            assert s.post("state")["owner"] == owner
        s.trigger("preview.popout")
        check_pop(s, renderer, 2)
        s.trigger("file.texdoc")
        wait_for("TeXdoc search", lambda: s.menu_open("TeX Documentation"))
        s.post("text", "amsmath")
        s.key("enter")
        wait_for("installed amsmath manuals", lambda: "manuals" in (s.post("menu")["menu"] or {}).get("title", ""))
        choices = [c["hint"] for c in s.post("controls")["controls"] if c["name"].startswith("menu.item.")]
        assert choices and "guide" in choices[0].lower(), choices
        if opts.capture:
            s.snapshot("texdoc")
        s.key("enter")
        wait_for("amsmath manual in its own tab", lambda: s.focused("amsldoc.pdf"))
        s.renderer("PDFium")
        state = s.post("state")
        assert state["preview"]["count"] > 10 and state["chrome"]["preview_owner"] == owner, state
        assert len(state["chrome"]["tabs"]) == 2 and not state["chrome"]["tabs"][1]["dirty"]
        assert state["documentPreview"]["page"] == 2
        s.trigger("preview.next_page")
        wait_for("manual navigation", lambda: s.post("state")["preview"]["page"] == 2)
        s.trigger("preview.next_page")
        wait_for("manual page 3", lambda: s.post("state")["preview"]["page"] == 3)
        check_pop(s, renderer, 2)
        if opts.capture:
            s.snapshot("amsmath")
        s.key("cmd+w")
        check_pop(s, renderer, 2)
        s.trigger("preview.popout")
        s.renderer(renderer)
        assert s.post("state")["preview"]["page"] == 2 and s.source() == PAPER
        s.trigger("preview.back")
        wait_for("independent history", lambda: s.post("state")["preview"]["page"] == 1)
    print("PASS TeXdoc Escape, Cmd-W, real amsmath, separate tab, PDFium controls, source history", flush=True)


if __name__ == "__main__":
    tests = dict(windows=windows, documentation=documentation)
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", action="append", choices=tests)
    args = configure(ap)
    for name in args.only or tests:
        tests[name](args)
