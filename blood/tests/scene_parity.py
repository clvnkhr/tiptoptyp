"""Compare real key, wheel and hover interactions to separately rendered CLI scenes."""
import argparse
import json
import subprocess
from document import configure, workspace, wait_for
from menus import menu, point, closed
from context import hover
from scenes import region, standalone
from sticky import scroll
from window_alignment import SOURCE, pixels

TOOLBAR = [
    ("file-menu", "menu.file", "File"),
    ("edit-menu", "menu.edit", "Edit"),
    ("view-menu", "menu.view", "View"),
    ("help-menu", "menu.help", "Help"),
    ("layout-menu", "view.layout", "Layout"),
    ("build-menu", "build.options", "Build"),
    ("window-color", "window.color", "Window theme"),
    ("commands", "application.command_palette", "Commands"),
]
TEX = r"""\documentclass{article}
\begin{document}
Before $f(x)=x^2$, after.
\[ \int_0^1 x^2\,dx = 1/3 \]
\end{document}
"""
STICKY = """= Energy estimates

Let $A$ generate a semigroup on $H$.

== The heat equation

#let energy(
  initial,
  decay: 0.5,
) = [
  Initial energy is #initial.
  #let rate = 2 * decay
  $ E(t) <= E(0) e^(-#rate t) $
  The rate is #rate.
  Next we apply this inequality to the solution.
  The bound holds for every positive time.
  Here we only use the energy estimate.
]

#energy(1)

""" + "\n".join(f"Sample {i}." for i in range(55))


def compare(s, opts, scene, bounds=None, detached=False, path=None):
    driven = s.post("preview-window", "snapshot") if detached else s.post("snapshot")
    cli = dict(driven, path=standalone(opts, opts.theme, scene, path or s.path))
    assert cli["path"] != driven["path"]
    left, right = pixels(opts.binary, driven), pixels(opts.binary, cli)
    if bounds is None:
        bounds = [(0, 0, left[1]/left[3], left[2]/left[3])]
    for box in bounds:
        a, b = region(left, box), region(right, box)
        # Fractions of a pen coordinate round once on the way through the
        # JSON driver. Allow a single channel step on the stroke's edge.
        if scene == "draw-symbol" and a != b:
            delta = [abs(l-r) for l, r in zip(a, b) if l != r]
            if len(a) == len(b) and len(delta) <= 512 and max(delta, default=0) == 1:
                continue
        if a != b:
            raise AssertionError((scene, box, driven["path"], cli["path"], sum(x != y for x, y in zip(a, b))))
    if opts.capture:
        print("Capture", scene, cli["path"], flush=True)


def toolbar(opts):
    with workspace("Toolbar.typ", SOURCE, opts, extra=("--ui-theme", opts.theme)) as s:
        s.renderer(opts.renderer)
        for scene, key, title in TOOLBAR:
            point(s, key)
            drop = menu(s, title)
            compare(s, opts, scene, [drop["bounds"]])
            s.key("escape")
            closed(s)
        s.select(0)
        s.key("shift+f10")
        compare(s, opts, "editor-context-menu", [menu(s, "Editor actions")["bounds"]])
        s.key("escape")
        assert s.source() == SOURCE == s.path.read_text()
        print("PASS", opts.renderer, "all eight toolbar menus and editor context match driven Metal frames", flush=True)
        s.trigger("preview.popout")
        wait_for("detached", lambda: len(s.post("windows")["windows"]) == 2)
        wait_for("painted", lambda: s.post("preview-window", "state")["preview"]["painted"])
        compare(s, opts, "preview-window", [(0, 0, 720, 32), (15, 60, 670, 350)], True)
        s.post("preview-window", "close")
        print("PASS", opts.renderer, "detached title controls and rendered page", flush=True)


def convert(opts):
    with workspace("Math.tex", TEX, opts, extra=("--ui-theme", opts.theme)) as s:
        s.renderer("PDFium")
        for scene, code in [("tex-inline-math-menu", "$"), ("tex-display-math-menu", r"\[")]:
            s.select(TEX.index(code) + len(code))
            s.key("shift+f10")
            parent = menu(s, "Editor actions")
            hover(s, "context.editor.convert_math")
            flyout = menu(s, "Convert math")
            compare(s, opts, scene, [parent["bounds"], flyout["bounds"]])
            s.key("escape")
            s.key("escape")
            closed(s)
            assert s.source() == TEX == s.path.read_text()
        print("PASS PDFium inline and display TeX flyouts match hover, including shortcuts", flush=True)


def editor(opts):
    with workspace("Pinned.typ", STICKY, opts, extra=("--ui-theme", opts.theme)) as s:
        s.renderer(opts.renderer)
        h = s.post("editor")["lineHeight"]
        for scene in ("sticky-context", "find-sticky-context"):
            if scene.startswith("find-"):
                s.key("cmd+alt+f")
                s.post("text", "energy")
                s.key("tab")
                s.post("text", "estimate")
                panel = s.post("find")["find"]
                assert panel["summary"] == "1 / 5", panel
            pinned = scroll(s, 7.5*h)
            assert [r["line"] for r in pinned] == [1, 5, 7, 8, 9, 10], pinned
            box = s.controls()["source"]
            compare_boxes = [(box["x"]-box["width"]/2, box["y"]-box["height"]/2, box["width"]-12, 10*h)]
            if scene.startswith("find-"):
                controls = s.controls()
                # Follow the rendered bar, including both input fields, the
                # match counter, all toggles, navigation and the close target.
                find = [controls[k] for k in ("find.toggle", "find.query", "find.replacement",
                                              "find.close", "edit.replace_all")]
                left = min(c["x"]-c["width"]/2 for c in find)
                top = min(c["y"]-c["height"]/2 for c in find)
                right = max(c["x"]+c["width"]/2 for c in find)
                bottom = max(c["y"]+c["height"]/2 for c in find)
                compare_boxes.append((left, top, right-left, bottom-top))
                compare(s, opts, "find-replace", compare_boxes[-1:])
            compare(s, opts, scene, compare_boxes)
            scroll(s, 0)
        assert s.source() == STICKY == s.path.read_text()
        print("PASS", opts.renderer, "sticky source, stacked signature and both complete Find bars match wheel and keyboard input", flush=True)


def dialogs(opts):
    from explorer import menu as file_actions
    legacy = ("\\documentclass{article}\n\\usepackage{ctex}\n\n\\begin{document}\n\\section{能量估计}\n"
              "热方程的解 $u(t)$\n\\[\n  E(t) \\leq E(0)e^{-2\\lambda t}.\n\\]\n\\end{document}\n").encode("gb18030")
    files = {"Copy.typ": "Keep.\n", "energy-cn.tex": legacy}
    prefs = {"auto_save": False, "ltex": {"enabled": False}, "floating_status_history": False}
    with workspace("energy.typ", "= Energy\n", opts, files, prefs, extra=("--ui-theme", opts.theme)) as s:
        s.renderer(opts.renderer)
        file_actions(s, s.path.name, "rename")
        wait_for("Rename", lambda: s.focused("Rename"))
        compare(s, opts, "rename-dialog")
        s.key("escape")
        s.replace("Edited.\n")
        s.key("cmd+w")
        wait_for("Save changes", lambda: s.focused("Save changes"))
        compare(s, opts, "save-dialog")
        s.button("Cancel")
        target = s.path.with_name("Copy.typ")
        s.post("save-as", str(target))
        wait_for("Overwrite", lambda: s.focused(f"{target.name} already exists"))
        compare(s, opts, "overwrite-dialog", path=target)
        s.button("Cancel")
        assert target.read_text() == "Keep.\n" and s.path.read_text() == "= Energy\n" and s.source() == "Edited.\n"
        s.restore()
        s.post("open", str(s.path.with_name("energy-cn.tex")))
        menu(s, "Import legacy text")
        assert "encoding.open" in s.controls()
        frame = s.post("frame")["frame"]
        w, h = frame["size"]
        x, y = (w-880)/2, 40+(h-568)*.28
        compare(s, opts, "encoding-import", [(x+11, y+11, 858, 490)])
        s.key("escape")
        assert s.path.read_text() == s.source() and s.path.with_name("energy-cn.tex").read_bytes() == legacy
        print("PASS", opts.renderer, "save, overwrite, rename and GB18030 import match real workflows", flush=True)


def file_views(opts):
    from explorer import menu as file_actions, target
    from tex_hints import maximize
    from thumbnails import tree, ICON
    from assets import page_ready
    files = {"figure.png": ICON, "reference.pdf": b"keep this file unchanged"}
    with workspace("appendix.typ", "= Notes\n", opts, files, extra=("--ui-theme", opts.theme)) as s:
        s.renderer(opts.renderer)
        tree(s, "figure.png")
        wait_for("thumbnail", lambda: s.post("tooltip")["card"])
        tip = s.post("tooltip")
        assert tip["card"]["kind"] == "Image"
        compare(s, opts, "asset-preview", [tip["box"]])
        s.key("escape")
        file_actions(s, "appendix.typ")
        compare(s, opts, "explorer-context-menu", [menu(s, "File actions")["bounds"]])
        s.key("escape")
        s.key("cmd+2")
        assert s.post("state")["chrome"]["layout"] == "Code"
        file = target(s, "figure.png")
        assert s.post("drag-files", file["x"], file["y"]+60)["accepted"]
        compare(s, opts, "explorer-drop", [(12, 89, 201, 172)])
        s.post("drag-files", "cancel")
        maximize(s, "Files")
        compare(s, opts, "explorer-maximized", [(5, 62, 215, 300)])
        maximize(s, "Files")
        s.key("cmd+3")
        s.trigger("tabs.use_for_preview")
        s.post("open", str(s.path.with_name("figure.png")))
        page_ready(s, "assetPreview")
        compare(s, opts, "tabs-image", [(280, 100, 540, 590)])
        s.key("cmd+w")
        # The standalone PDF tab is made from the compiled document in
        # a private folder, even if a reference.pdf already exists here.
        standalone(opts, opts.theme, "tabs-pdf", s.path)
        assert s.path.with_name("reference.pdf").read_bytes() == files["reference.pdf"]
        print("PASS", opts.renderer, "Explorer menu, drop, maximize, hover and asset tab match actual input", flush=True)


def highlights(opts):
    from highlights import start
    with workspace("Highlight.typ", SOURCE, opts, extra=("--ui-theme", opts.theme)) as s:
        s.renderer(opts.renderer)
        start(s)
        compare(s, opts, "highlight-settings")
        print("PASS full highlight settings window after search and direct capture", flush=True)


def brackets(opts):
    from settings_hint import control
    from settings_search import prefs
    src = "= Rainbow brackets\n\n#let a = (1, (2, 4))\n\nMath intervals: $ (0, (1, (2, 3]]] $\n\n#let b = (4, 5)\n"
    with workspace("Intervals.typ", src, opts, extra=("--ui-theme", opts.theme)) as s:
        s.renderer(opts.renderer)
        s.key("cmd+2")
        s.key("cmd+1")
        s.select(0)
        compare(s, opts, "rainbow-brackets", [(5, 58, 782, 195)])
        s.key("cmd+1")
        at = src.index("3]")
        s.select(at)
        pair = dict(left=dict(start=at-4, end=at-3), right=dict(start=at+1, end=at+2))
        wait_for("mixed interval", lambda: s.post("editor")["pair"] == pair)
        compare(s, opts, "delimiter-match", [(225, 58, 710, 195)])

        def ink():
            frame = pixels(opts.binary, s.post("snapshot"))
            body = region(frame, (238, 70, 680, 205))
            colors = ("7950b6", "b04b10", "956000") if opts.interactive else ("c6a5f5", "ffac73", "f6c65b")
            return tuple(body.count(bytes.fromhex(color)) for color in colors)

        orchid, sunset, round_color = ink()
        assert orchid > 0 and not sunset and round_color > 0, (orchid, sunset, round_color)
        s.post("setting", "rainbow_brackets")
        wait_for("bracket settings", lambda: s.focused("Settings"))
        h = control(s, "Mixed  ( ]")
        s.post("click", h["x"]+100, h["y"])
        drop = menu(s, h["hint"])
        assert drop["selected"] == "Orchid" and drop["count"] == 4
        samples = region(pixels(opts.binary, s.post("snapshot")), drop["bounds"])
        swatches = ("956000", "197348", "b04b10", "7950b6") if opts.interactive else ("f6c65b", "86d99f", "ffac73", "c6a5f5")
        assert all(samples.count(bytes.fromhex(color)) > 35 for color in swatches)
        if opts.capture:
            s.snapshot("bracket-palettes")
        s.key("up")
        s.key("return")
        closed(s)
        expected = ["Spectrum", "Forest", "Sunset", "Sunset"]
        wait_for("mixed palette", lambda: prefs(s).get("rainbow_brackets", {}).get("palettes") == expected)
        s.key("cmd+w")
        assert ink() == (0, orchid, round_color), ink()
        for enabled in (False, True):
            s.post("setting", "rainbow_brackets")
            wait_for("palette toggle", lambda: s.focused("Settings"))
            s.button("Rainbow brackets")
            wait_for("saved toggle", lambda: prefs(s)["rainbow_brackets"]["enabled"] == enabled)
            assert prefs(s)["rainbow_brackets"]["palettes"] == expected
            s.key("cmd+w")
            wait_for("rainbow redraw", lambda: s.post("editor")["rainbow"] == enabled)
            assert s.post("editor")["pair"] == pair
            assert ink() == ((0, orchid, round_color) if enabled else (0, 0, 0)), ink()
        assert s.path.read_text() == s.source() == src
        print("PASS", opts.renderer, "matched intervals, family ink, inline palette samples, persistence and live toggle", flush=True)
    src = '{\n  "sample": [[1, 2], [3, "test [ { } ]"]],\n  "inner": {"β": true}\n}\n'
    with workspace("data.json", src, opts, extra=("--ui-theme", opts.theme)) as s:
        s.select(src.index("1"))
        data = s.post("editor")
        assert data["language"] == "JSON" and data["pair"]["left"]["start"] == src.index("[1")
        s.select(src.index("{ }")+1)
        assert s.post("editor")["pair"]["left"]["start"] == src.index("[3")
        body = region(pixels(opts.binary, s.post("snapshot")), (218, 35, 570, 180))
        colors = ("007881", "b04b10", "197348") if opts.interactive else ("6dd3dd", "ffac73", "86d99f")
        assert all(body.count(bytes.fromhex(color)) > 10 for color in colors)
        if opts.capture:
            s.snapshot("json-brackets")
        assert s.path.read_text() == s.source() == src
        print("PASS JSON syntax, nesting and literal delimiters", flush=True)


def panels(opts):
    from handwriting import draw, recognized
    from preview_find import PAPER
    from tex_hints import maximize
    from mitex import ALL, mode
    args = ("--ui-theme", opts.theme)
    with workspace("Draw.typ", PAPER, opts, extra=args) as s:
        s.renderer(opts.renderer)
        maximize(s, "Draw symbol")
        draw(s, [(-52, -32), (48, -32)])
        draw(s, [(-2, -72), (-2, 68)])
        recognized(s, 2)
        compare(s, opts, "draw-symbol", [(10, 90, 190, 543)])
        s.key("cmd+alt+shift+h")
        x, y, w, h = menu(s, "Recent status")["bounds"]
        compare(s, opts, "status-log", [(x+11, y+7, 160, 36), (x+w-90, y+10, 71, 25)])
        s.key("escape")
        assert s.path.read_text() == s.source() == PAPER
        print("PASS", opts.renderer, "two actual strokes, candidates and history controls", flush=True)
    original = ALL + '= Example\n\n#mi(`x`)\n'
    with workspace("Dollars.typ", original, opts, extra=args) as s:
        s.key("cmd+2")
        s.key("cmd+1")
        s.key("cmd+alt+m")
        wait_for("projected math", lambda: mode(s)["active"])
        assert "$x$" in s.post("display")["display"]
        compare(s, opts, "mitex-dollars", [(4, 56, 750, 150)])
        assert s.path.read_text() == original
        print("PASS", opts.renderer, "miTeX projection and untouched canonical file", flush=True)
    source = "= Unicode review\n\nOrdinary Chinese: 普通中文\nInvisible: word\u200bword\nLookalike: аpple\nFull-width punctuation: ！\n"
    with workspace("Warnings.typ", source, opts, profile={"unicode_warnings": True}, extra=args) as s:
        s.key("cmd+2")
        s.trigger("view.problems")
        wait_for("three Unicode findings", lambda: sum(r["group"].endswith("Unicode") for r in s.post("problems")["issues"]) == 3)
        height = s.post("state")["window"]["size"][1]
        compare(s, opts, "writing-checks", [(235, 58, 419, 128), (242, height-175, 550, 75)])
        assert s.path.read_text() == s.source() == source
        print("PASS", opts.renderer, "Unicode markers and Problems rows", flush=True)
    with workspace("Error recovery.typ", PAPER, opts, extra=(*args, "--pdfium")) as s:
        s.renderer("PDFium")
        before = s.post("snapshot")
        s.button("preview.restore")
        s.button("preview.outline")
        wait_for("document outline", lambda: s.post("state")["preview"]["search"]["outline"] == 3)
        width, height = before["frame"]["size"]
        compare(s, opts, "preview-controls", [(width-360, 52, 332, 152)])
        baseline = pixels(opts.binary, before)
        marked = pixels(opts.binary, dict(before, path=standalone(opts, opts.theme, "pdfium-reveal", s.path)))
        # The first page gains the same reveal animation as a user jump.
        paper = (width-540, 70, 422, 350)
        delta = sum(a != b for a, b in zip(region(baseline, paper), region(marked, paper)))
        assert 350 < delta < 64000, delta
        print("PASS PDFium toolbar, loaded outline and timed reveal", flush=True)
    with workspace("Error recovery.typ", PAPER, opts, extra=args) as s:
        s.renderer(opts.renderer)
        before = s.post("snapshot")
        baseline = pixels(opts.binary, before)
        compiling = pixels(opts.binary, dict(before, path=standalone(opts, opts.theme, "preview-compiling", s.path)))
        assert region(baseline, paper) == region(compiling, paper)
        footer = (4, height-21, 235, 19)
        assert region(baseline, footer) != region(compiling, footer)
        assert s.path.read_text() == s.source() == PAPER
        print("PASS", opts.renderer, "compiling status with retained paper", flush=True)


def tooltips(opts):
    profile = {"english_grammar": False, "ltex": {"enabled": False}, "hover_delay_ms": 80}
    for scene, text, trigger in [
            ("function-tooltip", "#let distance = 42pt\n#set text(size: 12pt)\n#distance", "text"),
            ("diagnostic-tooltip", "= Diagnostic\n\n#let size = #42\n", "#42")]:
        with workspace("Notes.typ", text, opts, profile=profile, extra=("--ui-theme", opts.theme)) as s:
            diagnostic = scene == "diagnostic-tooltip"
            if diagnostic:
                wait_for("located error", lambda: len(s.post("problems")["issues"]) == 2)
                s.trigger("view.code")
                s.trigger("view.problems")
                s.post("focus", "source")
            else:
                s.renderer(opts.renderer)
            s.select(text.index(trigger) + (0 if diagnostic else 1))
            p = s.post("ime")
            s.post("hover", p["x"] + 2, p["y"] + 4)
            wait_for(scene, lambda: s.post("tooltip")["card"])
            tip = s.post("tooltip")
            if diagnostic:
                assert tip["card"]["kind"] == "Diagnostic" and tip["card"]["severity"] == 1
                assert "is not valid in code" in tip["card"]["text"]
                assert ("Hint: " in tip["card"]["text"]) == opts.interactive
            else:
                assert "let text(" in tip["card"]["text"] and "size:" in tip["card"]["text"]
            compare(s, opts, scene, [tip["box"], tip["origin"]])
            s.key("escape")
            assert not s.post("tooltip")["card"] and s.source() == s.path.read_text() == text
            print("PASS", opts.renderer, scene, "pointer and CLI card content, position and dismissal", flush=True)


def invalid(opts):
    names = json.loads(subprocess.check_output([opts.binary, "scenes"], timeout=5))
    assert len(set(names)) == len(names) and all(t[0] in names for t in TOOLBAR)
    with workspace("NoTable.typ", "One line.", opts) as s:
        for scene, code in [("unknown-scene", 2), ("table-editor-blah", 2), ("tex-inline-math-menu", 1),
                            ("table-editor", 1), ("sticky-context", 1), ("empty-workspace", 1),
                            ("diagnostic-tooltip", 1), ("function-tooltip", 1)]:
            p = subprocess.run([opts.binary, "--pdfium", "--ui-snapshot-scene="+scene,
                                "--ui-screenshot-exit", s.path], text=True, capture_output=True, timeout=18)
            assert p.returncode == code and not p.stdout and scene in p.stderr, (scene, p)
        assert s.path.read_text() == "One line." and not s.path.with_suffix(".pdf").exists()
        print("PASS unknown names and unsuitable sources never emit mislabeled frames", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    checks = {"toolbar": toolbar, "convert": convert, "editor": editor, "dialogs": dialogs, "files": file_views, "brackets": brackets, "highlights": highlights, "panels": panels, "tooltips": tooltips, "invalid": invalid}
    parser.add_argument("--only", action="append", choices=checks)
    options = configure(parser)
    options.theme = "forest-dark" if not options.interactive else "ocean-light"
    options.renderer = "Tinymist" if options.interactive else "PDFium"
    for name in options.only or checks:
        checks[name](options)
