"""Drive real source windows, using external names and real Metal glyphs."""
import argparse
import json
from pathlib import Path

from document import configure, workspace, wait_for
from sticky import units, strip, scroll
from window_alignment import pixels

DATA = Path(__file__).resolve().parents[1] / "resources"
PRIMARY = "= Examples\n\nExamples used in this project.\n"
SHELL = "Bourne Again Shell (bash)"
HEADERS = {
    "AppleScript": "#!/usr/bin/osascript", "C++": "// -*- C++ -*-", "C": "/* -*- Mode: C -*- */",
    "D": "#!/usr/bin/dmd -run", "Diff": "Index: hello", "Go": "// -*- Go -*-",
    "HTML": "<!DOCTYPE html>", "JavaScript": "#!/usr/bin/env node",
    "LaTeX Log": "This is pdfTeX, Version 3.141", "Makefile": "#!/usr/bin/make -f",
    "MultiMarkdown": "Format: Complete", "PHP": "<?php", "Perl": "#!/usr/bin/perl",
    "Python": "#!/usr/bin/env python3", "Ruby": "#!/usr/bin/env ruby",
    SHELL: "#!/bin/sh", "Textile": "textile", "XML": '<?xml version="1.0"?>', "YAML": "%YAML 1.2",
}
PROFILE = {"english_grammar": False, "ltex": {"enabled": False}, "highlight_local_uses": True}
PYTHON = """#!/usr/bin/env python3
# Reader for an adjacent script
from pathlib import Path

def read_log(path: str, limit=42):
    return Path(path).read_text('utf-8')[:limit]
"""
RUST = '''// Example
fn main() { let x = r##"hello "#
a "quoted" line
"##; let y = 42; }
'''
HTML = '''<!DOCTYPE html>
<html><style>span { color: red; }</style>
<body><script>const name="é"; // Greeting
console.log(name);</script></body>
</html>
'''
DOCS = """= Code samples

```python
# Reader
def times(x):
    return x * 42
```

```rust
fn main() { let total = 42; }
```

```unknown
plain payload
```
"""


def open_file(s, name):
    s.post("open", str(s.path.with_name(name)))
    wait_for(name, lambda: s.focused(name))
    return s.post("editor")


def close(s):
    s.key("cmd+w")
    wait_for("original editor", lambda: s.focused(s.path.name))
    assert s.source() == PRIMARY


def catalog(opts):
    # Use the bundled reference order, including competing extensions such as
    # .h. A multi-part suffix cannot be returned by Rust's Path::extension.
    grammars = json.loads((DATA / "grammars.json").read_text())["grammars"]
    assert {g["name"] for g in grammars if g["first"]} == set(HEADERS)
    by_ext = {ext.lower(): g["name"] for g in grammars for ext in g["extensions"] if "." not in ext}
    assert by_ext["h"] == "Objective-C" and by_ext["c"] == "C"
    cases = {}
    for index, (ext, language) in enumerate(by_ext.items()):
        if ext in {"tex", "ltx", "sty", "cls", "md", "markdown", "mdown", "svg", "bib", "json"}:
            continue
        name = f"file{index}.{ext.upper() if index % 2 else ext}"
        cases[name] = (language, "#!/bin/sh\ntext = 42\n")
    count = len(cases)
    for i, (lang, line) in enumerate(HEADERS.items()):
        cases[f"first{i}"] = (lang, line + "\ntext = 42\n")
    cases["unknown.extttt"] = ("Plain Text", "\n#!/bin/sh\n")
    cases["other.extttt"] = ("Python", HEADERS["Python"] + "\n")
    cases["plain.txt"] = ("Plain Text", PYTHON)
    cases["many.words.Rs"] = ("Rust", PYTHON)
    cases["noextension"] = ("Plain Text", "Keep this file plain\n")
    files = {k: v for k, (_, v) in cases.items()}
    with workspace("Paper.typ", PRIMARY, opts, files=files, profile=PROFILE, extra=opts.extra) as s:
        s.renderer(opts.renderer)
        for name, (expected, original) in cases.items():
            result = open_file(s, name)
            assert (result["language"], result["syntax"]) == ("Text", expected), (name, expected, result)
            assert not result["syntaxLimited"], (name, result)
            assert bool(result["syntaxLines"]) == (expected != "Plain Text"), (name, result)
            assert s.source() == original and s.path.with_name(name).read_text() == original
            close(s)
    print("PASS", count, "extension selections,", len(HEADERS), "first-line grammars, precedence and plain text", flush=True)


def frame(s, opts, label):
    event = s.post("snapshot")
    if opts.capture:
        print("Capture", label, event["path"], flush=True)
    colors = pixels(opts.binary, event)
    box = s.controls()["source"]
    height = s.post("editor")["lineHeight"]
    return lambda row, n=1: strip(colors, box, row*height, n*height)


def ink(opts, rgba, key):
    return rgba.count(bytes.fromhex(opts.ink[key][1:]) + b"\xff")


def expect(opts, rgba, *roles):
    absent = [role for role in roles if ink(opts, rgba, role) < 5]
    assert not absent, absent


def documents(opts):
    files = {"reader.py": PYTHON, "reader": PYTHON, "plain.txt": PYTHON, "index.RS": RUST, "page.html": HTML,
             "shell.sh": '#!/bin/sh\ncat <<END\nhello with emoji 🐟\nEND\necho "$HOME"\n',
             "note.txt": "first\nsecond\n"}
    with workspace("Paper.typ", PRIMARY, opts, files=files, profile=PROFILE, extra=opts.extra) as s:
        s.renderer(opts.renderer)
        # Pixel strips below use logical line numbers. Make room for the
        # whole Python return statement even with the native scroll track.
        s.trigger("view.code")
        s.post("resize", 1200, 640)
        d = open_file(s, "reader.py")
        assert d["syntax"] == "Python" and d["syntaxLines"] == 6
        python = frame(s, opts, "python")(1, 5)
        expect(opts, python, "keyword", "string", "number", "comment")
        s.select(PYTHON.index("42"), 2)
        assert s.post("editor")["syntaxLines"] == 6
        s.post("text", "123")
        assert s.source() == PYTHON.replace("42", "123")
        assert s.post("editor")["syntaxLines"] == 7
        s.key("cmd+z")
        assert s.source() == PYTHON and s.post("editor")["syntaxLines"] == 8
        close(s)

        assert open_file(s, "reader")["syntax"] == "Python"
        assert frame(s, opts, "shebang")(1, 5) == python
        for line, expected in [("#!/bin/sh", SHELL), ("just text", "Plain Text"), ("#!/usr/bin/env python3", "Python")]:
            s.select(0, units(s.source().splitlines()[0]))
            s.post("text", line)
            actual = s.post("editor")
            assert actual["syntax"] == expected and not actual["syntaxLimited"], actual
        assert s.source() == files["reader"]
        close(s)

        assert open_file(s, "plain.txt")["syntax"] == "Plain Text"
        plain = frame(s, opts, "plain")(1, 5)
        assert plain != python and not any(ink(opts, plain, k) for k in ("keyword", "number", "string", "comment"))
        close(s)
        assert open_file(s, "index.RS")["syntax"] == "Rust"
        rust = frame(s, opts, "rust")
        expect(opts, rust(2), "string")
        expect(opts, rust(3), "keyword", "number")
        close(s)
        assert open_file(s, "shell.sh")["syntax"] == SHELL
        sh = frame(s, opts, "shell")
        expect(opts, sh(2), "string")
        expect(opts, sh(4), "interpolated")
        close(s)
        assert open_file(s, "page.html")["syntax"] == "HTML"
        html = frame(s, opts, "html")
        expect(opts, html(2), "string", "keyword", "comment")
        assert not ink(opts, html(3), "comment")
        close(s)
        print("PASS actual keyword, string, comment and number pixels, heredoc, nested HTML, raw Rust string and one-line edit", flush=True)


def examples(opts):
    source = DOCS.replace("= Code samples", "# Code samples").replace("```rust\nfn main() { let total = 42; }\n```", "~~~sh\ncat /tmp/example\n~~~")
    for name, text in [("Code.typ", DOCS), ("Readme.md", source)]:
        with workspace(name, text, opts, profile=PROFILE, extra=opts.extra) as s:
            s.renderer("PDFium" if name.endswith(".md") else opts.renderer)
            s.trigger("view.code")
            s.post("resize", 1152, 670)
            body = frame(s, opts, name)
            expect(opts, body(3), "comment")
            expect(opts, body(4, 2), "keyword", "number")
            expect(opts, body(9), "interpolated")
            expect(opts, body(13), "string")
            assert not ink(opts, body(13), "keyword")
            s.select(text.index("python"), 6)
            s.post("text", "missing")
            plain = frame(s, opts, "unknown-"+name)(4, 2)
            assert not ink(opts, plain, "keyword") and ink(opts, plain, "string")
            s.key("cmd+z")
            assert s.source() == text and s.path.read_text() == text
    print("PASS Typst and Markdown tags, unknown and changed language, payloads and intact source", flush=True)



def settled(s):
    wait_for("syntax context", lambda: not s.post("editor")["syntaxPending"])
    return s.post("editor")


def traversal(opts):
    text = '"""open\n' + "return 456\n"*6000 + '"""\nif True: pass\n'
    hard = "# " + "x"*40000 + "\nreturn 453\n"
    files = {"book.py": text, "long.py": hard, "replace.py": PYTHON,
             "nested.js": "const x = 1;\n" + "("*5500 + "x\nconst y = 3;\n"}
    with workspace("Paper.typ", PRIMARY, opts, files=files, extra=opts.extra, profile=dict(PROFILE, line_wrap=False)) as s:
        s.renderer(opts.renderer)
        s.post("resize", 1024, 510)
        info = open_file(s, "book.py")
        height = info["lineHeight"]
        assert info["gutter"] >= 60, info
        scroll(s, height*2050)
        jumped = settled(s)
        assert not jumped["syntaxLimited"] and 2050 < jumped["syntaxLines"] < 2260, jumped
        distant = frame(s, opts, "distant-string")(0, 4)
        assert ink(opts, distant, "comment") + ink(opts, distant, "string") > 120
        assert not ink(opts, distant, "keyword")
        scroll(s, height*2051)
        step = settled(s)
        assert step["syntaxLines"] - jumped["syntaxLines"] <= 1
        scroll(s, height*2150)
        settled(s)
        scroll(s, height*2090)
        back = settled(s)
        assert back["syntaxLines"] - step["syntaxLines"] < 320, back
        assert not ink(opts, frame(s, opts, "backward")(0, 3), "keyword")
        # Navigate away while work is posted. A late timer cannot apply
        # the old triple-quoted state to the new Python document.
        scroll(s, height*5500)
        assert open_file(s, "replace.py")["syntax"] == "Python"
        expect(opts, frame(s, opts, "switched")(4, 2), "keyword", "number")
        s.key("cmd+w")
        wait_for("return to long script", lambda: s.focused("book.py"))
        scroll(s, height*4900)
        s.select(0, 3)
        s.post("text", "#")
        assert s.source().startswith("#open")
        scroll(s, height*2150)
        assert not settled(s)["syntaxLimited"]
        expect(opts, frame(s, opts, "edited-start")(1, 2), "keyword", "number")
        s.key("cmd+z")
        assert s.source() == text
        close(s)
        d = open_file(s, "long.py")
        assert d["syntaxLimited"] and not d["syntaxPending"]
        expect(opts, frame(s, opts, "long-line")(1), "keyword", "number")
        s.select(0, 39999)
        s.post("key", "backspace")
        assert not settled(s)["syntaxLimited"]
        s.key("cmd+z")
        assert s.source() == hard
        close(s)
        assert open_file(s, "nested.js")["syntaxLimited"]
        assert s.source() == files["nested.js"]
        close(s)
    print("PASS deep jump, four digits, one-line scroll, switch, stale edits, limits and recovery", flush=True)


def sparse(opts):
    files = {"gap.py": "\n"*880+"return 32\n"*72,
             "block.py": '"""\n'+"\n"*980+'"""\n'+"return 32\n"*46,
             "depth.py": "( \n"*65+"n\n"*4500+" )\n"*65+"return 42\n",
             "dense.js": "let n="+"x+1+"*7700+"0;\nconst normal=12;\n"}
    with workspace("Paper.typ", PRIMARY, opts, files=files, extra=opts.extra, profile=dict(PROFILE, line_wrap=False)) as s:
        s.renderer(opts.renderer)
        s.post("resize", 1024, 510)
        d = open_file(s, "gap.py")
        scroll(s, d["lineHeight"]*874)
        result = settled(s)
        assert not result["syntaxLimited"], result
        expect(opts, frame(s, opts, "blank-gap")(6, 3), "keyword", "number")
        close(s)
        d = open_file(s, "block.py")
        scroll(s, d["lineHeight"]*975)
        assert not settled(s)["syntaxLimited"]
        rows = frame(s, opts, "blank-comment")
        offset = round(s.post("editor")["scroll"]/d["lineHeight"])
        expect(opts, rows(982-offset), "keyword", "number")
        close(s)
        d = open_file(s, "depth.py")
        scroll(s, d["lineHeight"]*2782)
        assert not settled(s)["syntaxLimited"]
        assert s.source() == files["depth.py"]
        close(s)
        d = open_file(s, "dense.js")
        assert d["syntaxLimited"] and not d["syntaxPending"]
        expect(opts, frame(s, opts, "dense-code")(1), "keyword", "number")
        close(s)
    print("PASS blank runs, deep contexts and bounded work with syntax on the next line", flush=True)


def comparison(opts):
    from git_diff_ui import repository
    original = "#!/usr/bin/env python3\n# version one\nreturn 312\n"
    current = "#!/bin/sh\n# revision two\necho abc\n"
    with repository(opts, original, current, dict(PROFILE, auto_save=False), "Example") as (s, git, theme):
        assert s.post("editor")["syntax"] == SHELL
        s.trigger("git.compare")
        wait_for("comparison", lambda: s.post("comparison")["comparison"])
        controls = s.controls()
        shot = s.post("snapshot")
        if opts.capture:
            print("Capture", "comparison", shot["path"], flush=True)
        img = pixels(opts.binary, shot)
        height = s.post("editor")["lineHeight"]
        left = strip(img, controls["comparison"], height, height*4)
        right = strip(img, controls["source"], height, height*4)
        expect(opts, left, "keyword", "number", "comment")
        expect(opts, right, "interpolated", "comment")
        assert not ink(opts, right, "number")
        assert s.path.read_text() == current and s.source() == current
        assert git("show", "HEAD:Example").decode() == original
        print("PASS Git comparison independently selects Python and shell syntax", flush=True)


def literals(opts):
    content = '= Mixed escapes\n\n#mi("\\\\frac{1}{2}")\n#cmarker.render(markdown: "# Title")\n#mitext(`\\textbf{hello}`)\n'
    with workspace("Quoted.typ", content, opts, profile=PROFILE, extra=opts.extra) as s:
        s.trigger("view.code")
        s.post("resize", 1110, 560)
        inked = frame(s, opts, "quoted")
        expect(opts, inked(2), "number", "interpolated")
        expect(opts, inked(3), "label")
        assert s.path.read_text() == content and s.source() == content
    print("PASS quoted miTeX, Markdown and raw TeX in source without compilation", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    checks = {f.__name__: f for f in (catalog, documents, examples, comparison, traversal, sparse, literals)}
    parser.add_argument("--only", action="append", choices=checks)
    options = configure(parser)
    options.renderer = "Tinymist" if options.interactive else "PDFium"
    theme = "ocean-light" if options.interactive else "forest-dark"
    options.ink = next(t["colors"] for t in json.loads((DATA / "themes.json").read_text()) if t["id"] == theme)
    options.extra = ("--ui-theme", theme)
    for key in options.only or checks:
        checks[key](options)
