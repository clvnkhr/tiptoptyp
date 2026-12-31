"""Hold LSP publications across edits and folds, then deliver replacements in reverse order."""

import argparse
from pathlib import Path
import json
import sys


def server():
    inp = sys.stdin.buffer

    def send(**event):
        body = json.dumps({"jsonrpc": "2.0", **event}).encode()
        sys.stdout.buffer.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
        sys.stdout.buffer.flush()

    while True:
        line = inp.readline()
        if not line:
            break
        if not line.startswith(b"Content-Length:"):
            continue
        length = int(line.split(b":")[1])
        while inp.readline().strip():
            pass
        msg = json.loads(inp.read(length))
        name = msg.get("method")
        if name == "exit":
            return
        if "id" in msg:
            send(
                id=msg["id"],
                result={"capabilities": {"textDocumentSync": 1}}
                if name == "initialize"
                else None,
            )
        if name not in ("textDocument/didOpen", "textDocument/didChange"):
            continue
        params = msg["params"]
        doc = params["textDocument"]
        text = doc["text"] if "text" in doc else params["contentChanges"][0]["text"]
        version = doc["version"]
        line = next((i for i, t in enumerate(text.splitlines()) if "example" in t), 2)
        col = text.splitlines()[line].find("example")

        def issue(label):
            return dict(
                range={
                    "start": dict(line=line, character=col),
                    "end": dict(line=line, character=col + 7),
                },
                message=label,
                severity=1,
            )

        def publish(version, items):
            send(
                method="textDocument/publishDiagnostics",
                params=dict(uri=doc["uri"], version=version, diagnostics=items),
            )

        if name.endswith("Open"):
            publish(version, [issue("Original finding")])
        elif "PUBLISH" in text:
            publish(version, [issue("Replacement finding")])
            publish(version - 1, [issue("Out of order")])
        elif "CLEAN" in text:
            publish(version, [])
        else:
            publish(version - 1, [])
            publish(version - 1, [issue("Stale result")])


def check(opts):
    from document import wait_for, workspace
    from line_errors import SETTINGS
    from sticky import units

    profile = dict(
        SETTINGS,
        tex={
            "compiler": "Tectonic",
            "lint": False,
            "format_on_save": False,
            "texlab": {
                "mode": "Custom",
                "custom_path": sys.executable,
                "command": {"argv": f'-B "{Path(__file__).resolve()}" --server'},
            },
        },
    )
    source = "\\documentclass{article}\n\\begin{document}\nThis example needs work.\n\\section{One}\nSome body.\nMore.\n\\end{document}\n"
    with workspace("Retain.tex", source, opts, profile=profile) as s:
        s.renderer("PDFium")

        def errors():
            return [
                e for e in s.post("editor")["lineErrors"] if e["provider"] == "texlab"
            ]

        def hits():
            return [
                c
                for c in s.controls().values()
                if c["name"].startswith("editor.error.")
            ]

        wait_for("original LSP result", lambda: errors() and hits(), 10)
        orig = hits()[0]["name"]
        s.trigger("view.code")
        s.trigger("view.split_right")
        assert [b["errors"] for b in s.post("groups")["panes"]] == [1, 1]

        def held():
            rows = errors()
            assert (
                len(rows) == 1
                and rows[0]["link"] == "Waiting"
                and rows[0]["text"] == "Original finding"
            ), rows
            span = rows[0]["span"]
            assert (
                s.post("display")["display"].encode()[span["start"] : span["end"]]
                == b"example"
            )
            assert not hits()
            assert [b["errors"] for b in s.post("groups")["panes"]] == [1, 1]

        s.select(units(source[: source.index("This")]))
        s.post("paste", "猫\n")
        held()
        s.trigger("editor.collapse_all")
        assert "…" in s.post("display")["display"]
        assert not errors() and not hits()
        s.trigger("editor.expand_all")
        held()
        if opts.capture:
            s.snapshot("retained")
        s.key("cmd+z")
        held()
        s.key("cmd+shift+z")
        held()
        s.select(0)
        s.post("paste", "% PUBLISH\n")
        wait_for(
            "new LSP result",
            lambda: errors() and errors()[0]["text"] == "Replacement finding",
        )
        assert hits()[0]["name"] != orig
        s.replace(source + "% CLEAN\n")
        wait_for("empty LSP publication", lambda: not errors())
        assert not hits()
        assert [b["errors"] for b in s.post("groups")["panes"]] == [0, 0]
        s.trigger("view.join_editors")
        s.restore()
        print(
            "PASS diagnostic ownership across Unicode, fold, undo, redo, late replies and replacement",
            flush=True,
        )


if __name__ == "__main__":
    if sys.argv[1:] == ["--server"]:
        server()
    else:
        from document import configure

        check(configure(argparse.ArgumentParser()))
