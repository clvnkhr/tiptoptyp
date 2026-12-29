"""Validate the packaged data and the same bounded matcher the application uses."""
import ctypes
import json
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
WORD = ctypes.c_uint64


def check(lib):
    data = json.loads((ROOT / "resources/grammars.json").read_text())
    languages, scopes, expressions, rules, contexts = (
        data[k] for k in ("grammars", "scopes", "expressions", "matches", "contexts"))
    assert len(languages) == 75 and len(expressions) < 4096
    assert len({g["name"] for g in languages}) == len(languages)
    assert scopes[0] == "" and contexts[0] == {} and expressions[0] == ""
    for lang in languages:
        assert 0 < lang["start"] < len(contexts)
        assert 0 <= lang["first"] < len(expressions)
    for ctx in contexts:
        assert all(0 <= ctx.get(k, 0) < len(scopes) for k in ("meta", "content"))
        assert 0 <= ctx.get("prototype", 0) < len(contexts)
        assert all(0 <= index < len(rules) for index in ctx.get("rules", []))
    for rule in rules:
        assert 0 < rule["regex"] < len(expressions) and 0 <= rule["scope"] < len(scopes)
        assert 0 <= rule.get("inject", 0) < len(contexts)
        assert 0 <= rule.get("op", 0) <= 3
        assert all(0 < n < len(contexts) for n in rule.get("targets", []))
        pairs = rule.get("groups", [])
        assert not len(pairs) % 2 and all(0 <= n <= 15 for n in pairs[::2])
        assert all(0 <= n < len(scopes) for n in pairs[1::2])
        assert bool(rule.get("dynamic")) == ("\x1f" in expressions[rule["regex"]])
    print("PASS", len(languages), "languages,", len(contexts)-1, "contexts and", len(rules), "rules")

    rx = ctypes.CDLL(str(lib)).ttt_regex
    rx.argtypes = (WORD, ctypes.c_char_p, WORD, ctypes.c_char_p, WORD, WORD, ctypes.POINTER(WORD), WORD)
    rx.restype = WORD
    out = (WORD * 32)()

    def match(key, pattern, text, start=0, count=32):
        exp, line = pattern.encode(), text.encode()
        return rx(key, exp, len(exp), line, len(line), start, out, count)

    for key, expr in enumerate(expressions[1:], 1):
        dynamic = "\x1f" in expr
        pattern = re.sub("\x1f[0-9]", "literal", expr)
        assert match(0 if dynamic else key, pattern, "") != 2, (key, expr[:80])
    print("PASS", len(expressions)-1, "compiled expressions")
    assert match(0, r"(\d+)(x)?", "🧶🧶123") == 1
    assert list(out)[:6] == [8, 11, 8, 11, 12, 12]
    assert match(0, "^a", "aa", 1) == 0
    assert match(0, "(?=z)", "zzz", 1) == 1 and list(out)[:2] == [1, 1]
    assert match(0, ".", "🧶", 1) == 2
    assert match(0, "(", "bad") == 2
    assert match(0, ".", "a" * 32769) == 2 and match(0, ".", "ok", 0, 3) == 2
    assert match(0, "(a+)+b", "a" * 8192) == 2
    cs = max((expressions[r["regex"]] for r in rules
              if scopes[r["scope"]] == "invalid.illegal.unclosed-string-placeholder.cs"), key=len)
    assert match(0, cs, "🌊 after 287\n") == 0
    assert match(0, cs, 'x\\"y"') == 1 and list(out)[:2] == [0, 4]
    assert match(1, expressions[1], "#!/usr/bin/osascript") == 1
    assert match(1, expressions[1], "new text") == 0
    print("PASS byte ranges, missing captures, anchors, C# escapes, budgets and reuse")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="ttt patterns ") as temp:
        dylib = Path(temp) / "probe.dylib"
        subprocess.run(["xcrun", "clang", "-std=c17", "-Wall", "-Wextra", "-Werror",
                        "-O2", "-dynamiclib", ROOT / "native/pattern.m", "-licucore", "-o", dylib], check=True)
        check(dylib)
