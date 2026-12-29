"""Exercise identical-brightness scheme changes with private Blood UI hosts."""
import argparse
import json
from pathlib import Path
import plistlib
import tempfile

from document import configure, workspace
from source_languages import PROFILE, open_file, frame
from syntax import start, style, point
from window_alignment import pixels

PAPER = """= Palette examples
#let width = 12456
```py
def draw():
    return 12456
```
```js
const count = 12456;
```
"""
SCRIPT = "def draw():\n    return 12456\n# value\n"
LIGHT = {"control": "173a6d", "py": "a85a26", "other": "54d1e3",
         "typ": "344b7c", "num": "fff2b9", "keyword": "82ffc4"}
DARK = {"control": "3a1b42", "py": "51558a", "other": "fff68c",
        "typ": "124537", "num": "cdfaf1", "keyword": "ff93a7"}


def files(root):
    a = root / "Forest.sublime-color-scheme"
    b = root / "Ocean.tmTheme"
    for path, palette in ((a, LIGHT), (b, DARK)):
        cols = {k: "#" + v for k, v in palette.items()}
        base = {"background": "#1c2027", "foreground": "#f8fbfc"}
        rules = [
            {"scope": ["keyword.control", "storage.type"], "foreground": cols["keyword"],
             "background": cols["control"], "font_style": "bold italic underline"},
            {"scope": "source.python constant.numeric", "foreground": cols["num"],
             "background": cols["py"], "font_style": "bold"},
            {"scope": "constant.numeric", "foreground": cols["other"]},
            {"scope": "constant.numeric.typst", "foreground": cols["num"], "background": cols["typ"],
             "font_style": "bold italic underline"},
            {"scope": "comment", "background": base["background"] + "ff", "foreground": "#abdeb3"},
        ]
        if path == a:
            base["background"] = "rgb(28, 32, 39)"
            rules[0]["background"] = "color(var(ctrl) alpha(1))"
            payload = dict(globals=base, variables={"ctrl": cols["control"]}, rules=rules)
            path.write_text("// Sublime\n" + json.dumps(payload)[:-1] + ",}")
        else:
            settings = [{"settings": base}]
            for row in rules:
                scope = row.pop("scope")
                if isinstance(scope, list):
                    scope = ", ".join(scope)
                if "font_style" in row:
                    row["fontStyle"] = row.pop("font_style")
                settings.append({"scope": scope, "settings": row})
            path.write_bytes(plistlib.dumps(dict(settings=settings)))
    return a, b


def count(ink, hex_value):
    return ink.count(bytes.fromhex(hex_value + "ff"))


def inspect(rows, palette, other, *, block):
    i = 4 if block else 1
    python = rows(i)
    assert count(python, palette["control"]) > 500, "control background"
    assert count(python, palette["keyword"]) > 100, "keyword foreground and underline"
    assert count(python, palette["py"]) > 500, "Python number background"
    assert count(python, palette["num"]) > 50, "Python foreground"
    assert not count(python, other["control"]) and not count(python, other["py"])
    if block:
        assert count(rows(1), palette["typ"]) > 500
        assert count(rows(1), palette["num"]) > 100
        assert count(rows(7), palette["other"]) > 50
        assert not count(rows(7), palette["py"])
    else:
        assert count(rows(2), "abdeb3") > 5
        # If every token inherited the paper color, this comment would
        # cover the translucent editor with a dark, opaque rectangle.
        assert count(rows(2), "1c2027") < 8


def exercise(opts):
    with tempfile.TemporaryDirectory(prefix="ttt schemes ") as folder:
        a, b = files(Path(folder).resolve())
        raw = [p.read_bytes() for p in (a, b)]
        profile = dict(PROFILE, interface_theme="System",
                       light_theme={"source": "sublime", "value": str(a)},
                       dark_theme={"source": "sublime", "value": str(b)},
                       typst_overrides={"dark": {"styles": {"number": {"weight": 400}}}})
        with workspace("Paper.typ", PAPER, opts, files={"draw.py": SCRIPT}, profile=profile) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            for block in [True, False]:
                if not block:
                    assert open_file(s, "draw.py")["syntax"] == "Python"
                s.select(0)
                for mode, path, palette, other in [("light", a, LIGHT, DARK), ("dark", b, DARK, LIGHT),
                                                   ("light", a, LIGHT, DARK)]:
                    s.post("appearance", mode)
                    f = s.post("frame")["frame"]
                    assert f["palette"] == str(path) and f["transparent"], f
                    inspect(frame(s, opts, ("embedded-" if block else "source-") + path.stem),
                            palette, other, block=block)
                    assert s.source() == (PAPER if block else SCRIPT)
                if not block:
                    s.key("cmd+w")
            assert s.path.read_text() == PAPER and s.source() == PAPER
            start(s)
            for _ in range(23):
                if style(s)["role"] == "number":
                    break
                s.key("down")
            assert style(s)["role"] == "number"
            assert style(s)["style"] == {"weight": 400}
            for key in ("background", "foreground"):
                point(s, "syntax." + key)
                assert style(s)["valid"]
                snap = s.post("snapshot")
                if opts.capture:
                    print("Capture", key, snap["path"], flush=True)
                image = pixels(opts.binary, snap)[0]
                assert count(image, LIGHT["typ"]) > 1000 and count(image, LIGHT["num"]) > 100
                s.key("escape")
            s.key("escape")
            s.key("cmd+w")
            assert s.source() == PAPER
        assert raw == [p.read_bytes() for p in (a, b)]
    print("PASS Sublime and TextMate themes, same brightness, Python, JavaScript, Typst overrides and alpha", flush=True)


def contrast(opts):
    scheme = {"name": "Almost dark", "globals": {"background": "#202430", "foreground": "#2d303e",
              "line_highlight": "#89806845", "accent": "#111324", "gutter_foreground": "#17242a"},
              "rules": [{"scope": "comment", "foreground": "#899dad"},
                        {"scope": "constant.numeric.python", "foreground": "#ee2633"}]}
    source = "= Study\nThis paper collects 34 estimates.\n#let size = 676\n// Overview\n"
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder)/"dim.sublime-color-scheme"
        path.write_text(json.dumps(scheme))
        profile = dict(PROFILE, interface_theme="Dark", dark_theme={"source": "sublime", "value": str(path)})
        with workspace("Paper.typ", source, opts, profile=profile) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            assert s.post("frame")["frame"]["palette"] == str(path)
            rows = frame(s, opts, "contrast")
            light = rows(1, 2)
            for key in ("ee2633", "2d303e", "17242a"):
                assert count(light, key) == 0, key
            assert count(rows(3), "899dad") > 20
            assert sum(min(light[i:i+3]) > 108 and light[i+3] == 255 for i in range(0, len(light), 4)) > 800
            assert s.source() == source
    print("PASS low contrast text, gutter and language-specific selector isolation", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    contrast(options)
    exercise(options)
