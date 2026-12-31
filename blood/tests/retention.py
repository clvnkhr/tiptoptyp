"""Hold LSP publications across edits and folds, then deliver replacements in reverse order."""

import argparse
import hashlib
from pathlib import Path
import json
import sys


def offset(text, pos):
    rows = text.split("\n")
    row = rows[pos["line"]]
    units = pos["character"] * 2
    encoded = row.encode("utf-16-le")
    assert units <= len(encoded)
    return sum(len(s)+1 for s in rows[:pos["line"]]) + len(encoded[:units].decode("utf-16-le"))


def receipt(kind, text):
    return kind + " " + hashlib.sha256(text.encode()).hexdigest()[:16]


def server(incremental):
    inp = sys.stdin.buffer
    docs = {}
    sync = {"openClose": True, "change": 2} if incremental else 1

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
                result={"capabilities": {"textDocumentSync": sync}}
                if name == "initialize"
                else None,
            )
        if name == "textDocument/didClose":
            docs.pop(msg["params"]["textDocument"]["uri"], None)
        if name not in ("textDocument/didOpen", "textDocument/didChange"):
            continue
        params = msg["params"]
        doc = params["textDocument"]
        version = doc["version"]
        if name.endswith("Open"):
            kind, text = "open", doc["text"]
        else:
            old_version, old = docs[doc["uri"]]
            assert old_version < version
            change, = params["contentChanges"]
            if "range" in change:
                assert incremental and old_version + 1 == version
                start = offset(old, change["range"]["start"])
                end = offset(old, change["range"]["end"])
                assert start <= end
                kind = "range"
                text = old[:start] + change["text"] + old[end:]
            else:
                kind, text = "full", change["text"]
        docs[doc["uri"]] = version, text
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

        if incremental:
            publish(version, [issue(receipt(kind, text))])
        elif name.endswith("Open"):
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

    profile["tex"]["texlab"]["command"]["argv"] += " --incremental"
    source = "% 🦆measured Δ\n% αβ\n" + source
    with workspace("Incremental.tex", source, opts, profile=profile) as s:
        s.renderer("PDFium")

        def received(kind):
            expected = receipt(kind, s.source())
            wait_for("server reconstructed " + expected, lambda: any(
                item["provider"] == "texlab" and item["text"] == expected and item["link"] != "Waiting"
                for item in s.post("editor")["lineErrors"]
            ))

        received("open")
        s.select(units("% 🦆"))
        s.post("commit", "猫")
        received("range")
        s.key("backspace")
        received("range")
        s.select(units("% 🦆"), units("measured Δ\n% α"))
        s.post("paste", "one\n% two")
        received("range")
        s.key("cmd+z")
        received("range")
        assert s.source() == source
        s.key("cmd+shift+z")
        received("range")
        assert s.source() == source.replace("measured Δ\n% α", "one\n% two")
        s.restore()
        received("range")
        # Converting the final newline leaves an endpoint between CR and LF.
        # After a full replacement the next edit can use ranges immediately.
        crlf = source.replace("\n", "\r\n")
        s.replace(crlf)
        received("full")
        s.select(units("% 🦆measured Δ\r\n% α"))
        s.post("commit", "🍎")
        received("range")
        s.key("backspace")
        received("range")
        assert s.source() == crlf
        s.select(units("% 🦆"), units("measured Δ\r\n% α"))
        s.post("paste", "one\r\n% two")
        received("range")
        s.key("cmd+z")
        received("range")
        assert s.source() == crlf
        s.restore()
        received("full")
        print("PASS incremental LSP reconstruction across emoji, CRLF, multiline replacement, undo, redo and resync", flush=True)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--server"]:
        server("--incremental" in sys.argv)
    else:
        from document import configure

        check(configure(argparse.ArgumentParser()))
