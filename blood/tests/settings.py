"""Exercise the startup reader against isolated RON files and non-files."""

from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

BINARY = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / "out/tiptoptyp-dev"


def check(path, success):
    result = subprocess.run([BINARY, "--check-settings", path], timeout=4, capture_output=True)
    assert result.returncode == (0 if success else 1), (path, result.returncode, result.stderr)
    assert not result.stdout if not success else b"OK" in result.stdout


def main():
    with tempfile.TemporaryDirectory() as work:
        path = Path(work) / "app.ron"
        check(path, True)
        for body, ok in [
            ("{}", True),
            ('{ "egui": "untouched", "tiptoptyp.settings.v1": r#"{"line_wrap":true}"#, }', True),
            (json.dumps({"tiptoptyp.settings.v1":json.dumps({"tinymist_configuration":{"formatterProseWrap":False}})}), False),
            ('{"tiptoptyp.settings.v1":"[]"}', False),
            ("{", False),
            ('{"extra": [1]}', False),
        ]:
            path.write_text(body)
            check(path, ok)
            assert path.read_text() == body
        path.write_bytes(b"\xff")
        check(path, False)
        with path.open("wb") as file:
            file.truncate(16 * 1024 * 1024 + 1)
        check(path, False)
        check(work, False)
        pipe = Path(work) / "fifo"
        os.mkfifo(pipe)
        check(pipe, False)
        link = Path(work) / "linked"
        link.symlink_to(pipe)
        check(link, False)
        print("PASS settings preflight, bounds, FIFO and byte preservation")


if __name__ == "__main__":
    main()
