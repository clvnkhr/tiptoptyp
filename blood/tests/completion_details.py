"""Real completion providers, exact edits, visible samples and named Metal scenes."""
import argparse

from document import configure, workspace, wait_for
from project_fonts import REGULAR, SUBDIR
from scenes import region, standalone
from sticky import units
from window_alignment import pixels

PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "floating_status_history": False}


def showing(s):
    return s.post("completion")["completion"]


def complete(s, at):
    s.select(at)
    s.key("ctrl+space")
    wait_for("visible suggestions", lambda: showing(s))
    m = showing(s)
    assert not s.post("state")["modal"] and m["first"] == m["selected"] == 0, m
    assert 0 < len(m["rows"]) <= 10 and m["count"] <= 200
    return m


def same_pixels(opts, s, theme, scene, bounds):
    if not opts.capture:
        return
    driven = s.post("snapshot")
    named = dict(driven, path=standalone(opts, theme, scene, s.path))
    print("Capture", scene, driven["path"], flush=True)
    print("Capture", scene + "-CLI", named["path"], flush=True)
    assert named["path"] != driven["path"]
    assert region(pixels(opts.binary, driven), bounds) == region(pixels(opts.binary, named), bounds), scene


def accept(s, source, final, key="tab", pointer=None):
    if pointer is not None:
        s.button(f"completion.item.{pointer}")
    else:
        s.key(key)
    assert not showing(s) and s.source() == final, (s.source(), final)
    s.key("cmd+z")
    assert s.source() == source and not showing(s)
    s.key("cmd+shift+z")
    assert s.source() == final
    s.key("cmd+z")
    assert s.source() == source


def fonts(opts, theme, engine):
    source = '#set text(font: "Georgia", size: 12pt)\n= Choosing a font\nBody.\n'
    with workspace("Typeface.typ", source, opts, profile=PROFILE, extra=("--ui-theme", theme)) as s:
        s.renderer(engine)
        at = source.index("Georgia")
        m = complete(s, at)
        assert m["count"] > 20 and all(row["kind"] == "font" for row in m["rows"])
        assert any(row["sample"] for row in m["rows"])
        same_pixels(opts, s, theme, "font-completion", m["bounds"])
        s.key("up")
        last = showing(s)
        assert last["first"] > 0 and last["selected"] == m["count"] - 1
        assert len(last["rows"]) == len(m["rows"])
        s.key("down")
        assert showing(s)["rows"] == m["rows"]
        s.key("escape")
        assert not showing(s)
        m = complete(s, at + 2)
        index = next(i for i, v in enumerate(m["rows"]) if v["label"] != "Georgia" and v["sample"])
        accept(s, source, source.replace("Georgia", m["rows"][index]["label"]), pointer=index)
        s.select(at, len("Georgia"))
        s.post("text", "Grg")
        wait_for("automatic font suggestion", lambda: showing(s))
        row = showing(s)["rows"][0]
        assert row["label"] == "Georgia" and row["sample"], row
        accept(s, source.replace("Georgia", "Grg"), source, "return")
        s.restore()
    print("PASS", engine, "font names, virtual rows, automatic fuzzy search, pointer, Return, undo and redo", flush=True)
    source = '#set text(font: "Hack")\n= Project\n'
    with workspace("FontProject.typ", source, opts, files={f"{SUBDIR}/{REGULAR.name}": REGULAR.read_bytes()},
                   profile=PROFILE) as s:
        s.renderer(engine)
        at = source.index("Hack") + 3
        row = complete(s, at)["rows"][0]
        assert row["label"] == "Hack" and row["sample"], row
        s.key("escape")
        s.select(at - 3, 4)
        s.post("text", "Hac")
        wait_for("project face", lambda: showing(s) and showing(s)["rows"][0]["label"] == "Hack")
        accept(s, source.replace("Hack", "Hac"), source)
        s.restore()
    print("PASS", engine, "completion discovers and draws a workspace font", flush=True)


def unicode_symbols(opts, theme, engine):
    source = "= Symbols\n\n#sym.alpha fits here.\n"
    with workspace("Symbols.typ", source, opts, profile=PROFILE, extra=("--ui-theme", theme)) as s:
        s.renderer(engine)
        at = source.index("alpha")
        m = complete(s, at)
        assert m["count"] > 30
        row = m["rows"][0]
        assert (row["kind"], row["label"], row["symbol"], row["detail"]) == ("unicode", "AA", "𝔸", "U+1D538"), row
        same_pixels(opts, s, theme, "unicode-completion", m["bounds"])
        accept(s, source, source.replace("alpha", "AA"))
        complete(s, at)
        for key in ["a", "l", "p", "backspace", "p"]:
            s.key(key)
            current = showing(s)
            assert current and current["rows"], (key, current)
        assert current["rows"][0]["label"] == "alpha"
        accept(s, source.replace("alpha", "alpalpha"), source)
        s.restore()
        s.select(at + 3, 2)
        s.key("backspace")
        m = complete(s, at + 3)
        row = m["rows"][0]
        assert (row["label"], row["symbol"], row["detail"]) == ("alpha", "α", "U+03B1"), row
        accept(s, source.replace("alpha", "alp"), source, pointer=0)
        s.restore()
    print("PASS", engine, "Tinymist symbol, non-BMP code point, mid-name insertion, prefix filter and undo", flush=True)


def embedded(opts, engine):
    cases = [
        (r'#mi(`\al|`)', r'\alpha', r'#mi(`\alpha`)'),
        (r'#mi(`\newcommand{\myvector}[1]{#1}`) #mi(input: `\myv|`)', r'\myvector',
         r'#mi(`\newcommand{\myvector}[1]{#1}`) #mi(input: `\myvector`)'),
        ('```latex\n\\sec|\n```', r'\section', '```latex\n\\section\n```'),
        (r'😀 #mi("é \\al|x")', r'\alpha', r'😀 #mi("é \\alpha")'),
    ]
    for marked, label, expected in cases:
        source = marked.replace("|", "") + "\n"
        with workspace("Embedded.typ", source, opts, profile=PROFILE) as s:
            m = complete(s, units(marked.split("|")[0]))
            row = m["rows"][0]
            assert (row["kind"], row["label"]) == ("tex", label), row
            if label == r"\myvector":
                assert row["detail"].endswith("document macro")
                if opts.capture:
                    s.snapshot("embedded-command")
            accept(s, source, expected + "\n")
    source = '#import "@preview/mitex:0.2.7": mi\n#mi(`\\alpha`)\n'
    with workspace("Projected.typ", source, opts, profile=PROFILE) as s:
        s.renderer(engine)
        s.key("cmd+alt+m")
        display = s.post("display")["display"]
        at = display.index("alpha")
        assert display.endswith("$\\alpha$\n")
        m = complete(s, at + 1)
        assert all(row["kind"] == "tex" for row in m["rows"])
        row = next(v for v in m["rows"] if v["label"] != r"\alpha")
        s.button(f'completion.item.{m["rows"].index(row)}')
        assert s.post("display")["display"] == display.replace(r"\alpha", row["label"])
        s.key("cmd+z")
        assert s.post("display")["display"] == display and s.source() == source
    print("PASS", engine, "raw, tagged, named, quoted, document macro and projected TeX command edits", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    theme = "ocean-light" if options.interactive else "forest-dark"
    engine = "Tinymist" if options.interactive else "PDFium"
    fonts(options, theme, engine)
    unicode_symbols(options, theme, engine)
    embedded(options, engine)
