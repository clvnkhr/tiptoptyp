"""Rebuild the editor grammar tables from the same locked Syntect data.

This is an offline import step. The app reads only the generated tables.
The source is a bincode SyntaxSet with independently compressed contexts.
Pin its digest before interpreting any sizes, references or expressions.
"""
import argparse
from functools import lru_cache
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import zlib

DEST = Path(__file__).with_name("resources") / "grammars.json"
SHA256 = "d740b20c12e40b678b9f1012401e1969aaa5cd55f1ab329ffeb94d746b06a5c0"


class Reader:
    def __init__(self, data):
        self.stream = io.BytesIO(data)

    def bit(self):
        return self.stream.read(1) == b"\1"

    def number(self):
        return struct.unpack("<Q", self.stream.read(8))[0]

    def tag(self):
        return struct.unpack("<I", self.stream.read(4))[0]

    def blob(self):
        return self.stream.read(self.number())

    def text(self):
        return self.blob().decode("utf-8")

    def sequence(self, read):
        return [read() for _ in range(self.number())]

    def pair(self):
        return self.number(), self.number()

    def reference(self):
        kind = self.tag()
        if kind == 4:
            return self.pair()
        # Two optional includes have no target in the distributed grammars.
        if kind == 0 and self.text() == "double_quote":
            return None
        raise ValueError(f"unexpected context reference {kind}")

    def pattern(self):
        if self.tag():
            return self.reference()
        dynamic = self.bit()
        expression = self.text()
        scopes = self.sequence(self.text)
        captures = self.sequence(lambda: (self.number(), self.sequence(self.text))) if self.bit() else []
        operation = self.tag()
        targets = self.sequence(self.reference) if operation < 2 else []
        prototype = self.reference() if self.bit() else None
        return expression, dynamic, scopes, captures, operation, targets, prototype

    def context(self):
        meta = self.sequence(self.text)
        content = self.sequence(self.text)
        self.bit()  # already resolved by the linked prototype below
        clear = (self.number() if self.tag() == 0 else 255) if self.bit() else 0
        prototype = self.pair() if self.bit() else None
        captures = self.bit()
        return meta, content, clear, prototype, captures, self.sequence(self.pattern)

    def language(self):
        name = self.text()
        extensions = self.sequence(self.text)
        self.text()  # file scope, also present on the entry context
        first = self.text() if self.bit() else ""
        self.bit()  # hidden grammars still participate in includes
        self.sequence(lambda: (self.text(), self.text()))  # expanded variables
        body = Reader(zlib.decompress(self.blob()))
        ids = {body.text(): body.pair() for _ in range(body.number())}
        contexts = body.sequence(body.context)
        if body.stream.read(1):
            raise ValueError(f"unexpected data after {name}")
        return name, extensions, first, ids["__start"], contexts


def icu(expression, dynamic=False):
    """Preserve Oniguruma character classes under ICU extended mode."""
    # Flatten an ambiguous nested repetition in the C# string rule. It
    # consumes an ordinary character first, then plain or escaped characters.
    if expression == r'([^}"\\]+(\\.)*)+(?="(?!"))':
        return r'[^}"\\](?:[^}"\\]|\\.)*+(?="(?!"))'
    depth = 0

    def convert(match):
        nonlocal depth
        part = match[0]
        if part == "[":
            depth += 1
        if part == "]":
            depth -= 1
        if part in ("{", "}") or (depth > 0 and part == "#"):
            return "\\" + part
        if depth > 0 and part == " ":
            return r"\x20"
        if part == r"\h":
            return "[0-9a-fA-F]"
        if part.startswith("{,"):
            return "{0" + part[1:]
        # A back reference to the opening match (e.g. a heredoc terminator)
        # is a quoted literal filled in by the owning parser frame.
        if dynamic and len(part) == 2 and part[1] in "123456789":
            return "\x1f" + part[1]
        return part

    return re.sub(r"\\[pPx]\{[^{}]+\}|\{(?:\d+|\d*,\d*)\}|\\.|[{}\[\]# ]", convert, expression) or "(?:)"


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def convert(data):
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError("expected the locked syntect 5.3.0 default_newlines.packdump")
    src = Reader(data)
    languages = src.sequence(src.language)
    refs = {(i, j): ctx for i, (*_, group) in enumerate(languages) for j, ctx in enumerate(group)}
    # Zero means absent for all context links.
    indexes = {ref: n for n, ref in enumerate(refs, 1)}
    scopes = {"": 0}
    expressions = {"": 0}
    matches = []
    known = {}

    def scope(names):
        return scopes.setdefault(" ".join(names), len(scopes))

    def regex(pattern, dynamic=False):
        return expressions.setdefault(icu(pattern, dynamic), len(expressions))

    def rule(pattern):
        text, dynamic, names, captures, op, targets, prototype = pattern
        item = {"regex": regex(text, dynamic), "scope": scope(names)}
        if captures:
            item["groups"] = [x for n, stack in captures for x in (n, scope(stack))]
        if op != 3:
            item["op"] = op + 1
        if targets:
            item["targets"] = [indexes[ref] for ref in targets]
        if prototype:
            item["inject"] = indexes[prototype]
        if dynamic:
            item["dynamic"] = True
        key = compact(item)
        if key not in known:
            known[key] = len(matches)
            matches.append(item)
        return known[key]

    @lru_cache(None)
    def include(ref):
        flat = []
        for pattern in refs[ref][-1]:
            if not pattern:
                continue
            if len(pattern) == 2:
                flat.extend(include(pattern))
            else:
                flat.append(rule(pattern))
        return list(dict.fromkeys(flat))

    grammars = [
        dict(name=name, extensions=ext, first=regex(first) if first else 0, start=indexes[entry])
        for name, ext, first, entry, _ in languages
    ]
    contexts = [{}]
    for ref, (meta, content, clear, proto, capture, _) in refs.items():
        ctx = dict(meta=scope(meta), content=scope(content), clear=clear, capture=capture,
                   prototype=indexes[proto] if proto else 0, rules=include(ref))
        contexts.append({key: value for key, value in ctx.items() if value})
    tables = dict(grammars=grammars, scopes=list(scopes), expressions=list(expressions),
                  matches=matches, contexts=contexts)
    groups = [compact(key) + ":[\n" + ",\n".join(map(compact, values)) + "\n]" for key, values in tables.items()]
    return "{\n" + ",\n".join(groups) + "\n}\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pack", nargs="?", type=Path)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    pack = args.pack or next(Path.home().glob(".cargo/registry/src/*/syntect-5.3.0/assets/default_newlines.packdump"))
    result = convert(pack.read_bytes())
    if args.write:
        DEST.write_text(result)
    if result != DEST.read_text():
        raise SystemExit("stale syntax tables")
    print("PASS", DEST.name, hashlib.sha256(result.encode()).hexdigest())
