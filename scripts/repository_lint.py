"""Check first-party code against its Git parent without a writable debt allowance."""
import argparse
import ast
from collections import Counter
from functools import cache
from importlib import import_module
import os
from pathlib import Path
import re
import subprocess
import sys

from tree_sitter import Language, Parser, Query, QueryCursor

LANGUAGES = {suffix: name for name, suffixes in dict(
    rust="rs", python="py", javascript="js mjs cjs", bash="sh", swift="swift",
    toml="toml", yaml="yml yaml", cpp="cpp hpp c h vert frag",
).items() for suffix in suffixes.split()}
TASK = re.compile(r"\b(?i:TODO|FIXME|XXX)\b|\bHACK\b|\b(?i:hack)\b(?=\s*[:(]|$)")
CODE = re.compile(
    r"(?:let (?:mut )?\w+|(?:const|var) \w+)\s*=|(?:return|use) .+;|(?:pub )?fn \w+\("
    r"|(?:async )?def \w+\(.*\).*:$|(?:if|for|while) .+:$|(?:async )?function \w+\(.*\)\s*\{"
)
SOURCE_PATH = re.compile(rb"""[.](rs|swift|py)['"]""")
NARRATION = re.compile(r"(?:arrange|act|assert|setup|teardown|step \d+|end (?:if|for|while))[:.!]?$", re.I)
PROTECTED = re.compile(r"(?://[!/](?!/)|/\*[!*]|#!|# (?:type:|noqa|shellcheck|pragma|fmt:)|//\s*(?:SAFETY:|swiftlint))")


@cache
def parser(language):
    grammar = Language(import_module("tree_sitter_" + language).language())
    names = {grammar.node_kind_for_id(i) for i in range(grammar.node_kind_count)
             if grammar.node_kind_is_named(i)}
    kinds = {n for n in names if n == "comment" or n.endswith("_comment") and n != "doc_comment"}
    kinds.update(names & {"macro_invocation", "call_expression", "command", "token_tree"})
    return Parser(grammar), Query(grammar, " ".join(f"({kind}) @node" for kind in sorted(kinds)))


def python_issues(source):
    tree = ast.parse(source)
    parsed_inputs = {arg for call in ast.walk(tree) if isinstance(call, ast.Call)
                     and isinstance(call.func, ast.Attribute) and call.func.attr == "parse"
                     for arg in call.args}
    for node in ast.walk(tree):
        if not isinstance(node, ast.Call):
            continue
        name = node.func
        if node not in parsed_inputs and isinstance(name, ast.Attribute) and name.attr == "read_text" and any(
                isinstance(part, ast.Constant) and isinstance(part.value, str)
                and part.value.endswith((".rs", ".swift", ".py")) for part in ast.walk(name.value)):
            yield node.lineno, "source inspection", name.attr
        if isinstance(name, ast.Attribute) and name.attr == "record" and node.args:
            for keyword in node.keywords:
                if keyword.arg in {"action", "time"}:
                    yield node.lineno, "reserved event field", keyword.arg
        if ((isinstance(name, ast.Attribute) and name.attr in {"getsource", "getsourcelines"})
                or (isinstance(name, ast.Name) and name.id in {"getsource", "getsourcelines"})):
            yield node.lineno, "source inspection", name.id if isinstance(name, ast.Name) else name.attr
        if (isinstance(name, ast.Attribute) and name.attr in {"run", "Popen", "call", "check_call", "check_output"}
                and node.args):
            command = node.args[0]
            if isinstance(command, (ast.Tuple, ast.List)) and command.elts:
                command = command.elts[0]
            if isinstance(command, ast.Constant) and isinstance(command.value, str):
                if Path(command.value.split(" ", 1)[0]).name == "screencapture":
                    yield node.lineno, "desktop capture", command.value


def issues(language, source):
    if language == "python":
        yield from python_issues(source)
    parse, query = parser(language)
    root = parse.parse(source).root_node
    seen = set()
    for node in sorted(QueryCursor(query).captures(root).get("node", []), key=lambda n: n.start_byte):
        line = node.start_point.row + 1
        if node.type == "token_tree":
            parts = node.named_children
            for function, arguments in zip(parts, parts[1:]):
                if (function.type == "identifier" and function.text in {b"include_str", b"read_to_string"}
                        and arguments.type == "token_tree" and SOURCE_PATH.search(arguments.text)):
                    yield function.start_point.row + 1, "source inspection", function.text.decode()
            continue
        if node.type in {"call_expression", "macro_invocation", "command"}:
            target = node.child_by_field_name("function" if node.type == "call_expression" else
                                              "macro" if node.type == "macro_invocation" else "name")
            if language == "swift" and node.named_child_count:
                target = node.named_children[0]
            if target is None:
                continue
            call = target.text.decode().strip("\"'")
            name = call.rsplit("::", 1)[-1].rsplit(".", 1)[-1]
            if call.endswith("Command::new") and re.search(rb'"(?:/usr/sbin/)?screencapture"', node.text):
                yield line, "desktop capture", call
            if name in {"CGWindowListCreateImage", "CGDisplayCreateImage", "screencapture", "/usr/sbin/screencapture"}:
                yield line, "desktop capture", name
            if name in {"include_str", "read_to_string", "readFileSync"}:
                if SOURCE_PATH.search(node.text):
                    parent = node.parent.parent if node.parent else None
                    function = parent.child_by_field_name("function") if parent else None
                    if not function or function.text.split(b"::")[-1] != b"parse_file":
                        yield line, "source inspection", name
            continue
        raw = node.text.decode()
        if PROTECTED.match(raw) or re.search(r"SPDX-|copyright|licen[sc]e", raw, re.I):
            continue
        for offset, part in enumerate(raw.splitlines()):
            text = " ".join(re.sub(r"^(?://+|#+|/\*+|\*)\s*", "", part.strip()).split())
            if TASK.search(text):
                yield line + offset, "untracked task", text
            if CODE.match(text):
                yield line + offset, "disabled code", text
            if NARRATION.fullmatch(text):
                yield line + offset, "step narration", text
            if len(text) >= 60:
                if text in seen:
                    yield line + offset, "repeated comment", text
                seen.add(text)


def regressions(language, old, new):
    allowed = Counter((rule, text) for _, rule, text in issues(language, old))
    for line, rule, text in issues(language, new):
        key = rule, text
        if rule in {"source inspection", "reserved event field", "desktop capture"} or not allowed[key]:
            yield line, rule, text
        else:
            allowed[key] -= 1


def git(*args):
    return subprocess.check_output(["git", *args])


def check(base):
    revision = git("rev-parse", "--verify", "--end-of-options", base + "^{commit}").decode().strip()
    tracked = git("ls-files", "-z", "--cached")
    other = git("ls-files", "-z", "--others", "--exclude-standard")
    existing = set(git("ls-tree", "-r", "-z", "--name-only", revision).split(b"\0"))
    failures = checked = 0
    for path in sorted(set((tracked + other).split(b"\0"))):
        file = Path(os.fsdecode(path))
        language = LANGUAGES.get(file.suffix[1:])
        if not language or file.parts[0] in {"vendor", "output"} or file.is_symlink() or not file.is_file():
            continue
        checked += 1
        current = file.read_bytes()
        if not any(issues(language, current)):
            continue
        old = git("cat-file", "blob", revision + ":" + str(file)) if path in existing else b""
        for line, rule, text in regressions(language, old, current):
            print(f"{file}:{line}: {rule}: {text}")
            failures += 1
    print(f"Repository lint compared {checked} files with {revision[:12]}, {failures} violations.")
    return bool(failures)


if __name__ == "__main__":
    arguments = argparse.ArgumentParser(description=__doc__)
    arguments.add_argument("--base", default=os.environ.get("AUDIT_BASE") or "HEAD")
    base = arguments.parse_args().base
    if set(base) == {"0"}:
        base = "HEAD^"
    sys.exit(check(base))
