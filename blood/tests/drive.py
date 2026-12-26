"""Exercise the public CLI with private files and no desktop input."""

import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
TTT = ROOT / "blood/out/ttt"


def invoke(path, requests, expected=0):
    payload = "\n".join(req if isinstance(req, str) else json.dumps(req) for req in requests)
    done = subprocess.run([TTT, "drive", "--pdfium", *([path] if path else [])], input=payload,
                          text=True, cwd=ROOT, capture_output=True, timeout=35)
    assert done.returncode == expected, (done.returncode, done.stderr[-320:])
    responses = [json.loads(line) for line in done.stdout.splitlines()]
    assert len(responses) == len(requests), (len(responses), len(requests))
    for reply in responses:
        assert reply["active"] is False and reply["isolated"] is True
    return responses


def main():
    commands = json.loads(subprocess.check_output([TTT, "commands", "save"]))
    assert "file.save" in {command["id"] for command in commands}
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "new source.typ"
        text = "= a🍎e\n\nA paragraph.\n"
        result = invoke(None, ["command file.new", ["text", text], ["save-as", str(path)], "source",
                               "wait preview 15000", "snapshot", "state", "quit"])
        assert all(r["ok"] for r in result), result
        assert path.read_text() == result[3]["source"] == text
        assert result[4]["preview"]["painted"]
        assert Path(result[5]["path"]).is_file()
        assert result[6]["window"]["hidden"]
        print("PASS new, JSON text, save-as, preview and viewport")
        reply = invoke(path, ["select 4 1", "select 3 2", "key cmd+c", "clipboard", "text Pear",
                              "wait preview 1", "wait preview 15000", "source", "quit", "button Discard"])
        assert not reply[0]["ok"] and reply[1]["ok"] and reply[3]["clipboard"] == "🍎"
        assert not reply[5]["ok"] and reply[6]["ok"]
        assert reply[7]["source"] == text.replace("🍎", "Pear")
        assert path.read_text() == text
        print("PASS UTF-16 ranges, private clipboard, wait timeout, recovery and discard")
        reply = invoke(path, ["key cmd+a", "text Unsaved", "unknown"], 3)
        assert not reply[-1]["ok"] and path.read_text() == text
        print("PASS malformed command and unsaved EOF")


if __name__ == "__main__":
    main()
