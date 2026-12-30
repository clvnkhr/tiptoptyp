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
        for preamble, ok in [(False, False), (" \n", False), ("#let render-markdown(body) = [", False),
                             ("#let render-markdown(body) = [#body]", True)]:
            path.write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps({"markdown_preamble": preamble})}))
            check(path, ok)
        for tool, ok in [
            ({"mode": "Custom", "custom_path": ""}, False),
            ({"mode": "Bundled", "custom_path": ""}, True),
            ({"command": {"environment": {"X": "Y"}}}, False),
            ({"command": {"argv": "watch --diagnostic-format short --input 'x=a b'"}}, True),
            ({"command": {"argv": "compile --diagnostic-format short --root=elsewhere"}}, False),
            ({"command": {"argv": "fonts"}}, False),
        ]:
            path.write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps({"typst": tool})}))
            check(path, ok)
        for tex, ok in [
            ({"texlab": {"command": {"directory": "relative"}}}, False),
            ({"badness": {"command": {"argv": "check"}}}, False),
            ({"tectonic": {"command": {"argv": "-X compile --untrusted --outdir path"}}}, False),
            ({"tectonic": {"command": {"argv": "-X --chatter minimal compile --untrusted"}}}, True),
            ({"tex_fmt": {"command": {"argv": "--stdin --quiet"}}}, True),
            ({"tex_fmt": {"command": {"argv": "--stdin --quiet --format-math --indent-sections"}}}, True),
            ({"tex_fmt": {"command": {"argv": "--stdin --quiet --diff"}}}, False),
            ({"tex_fmt": {"command": {"argv": "--stdin --quiet --check"}}}, False),
            ({"tex_fmt": {"command": {"argv": "--stdin --help"}}}, False),
            ({"badness_ignored_codes": [0]}, False),
            ({"badness_ignored_codes": []}, True),
            ({"latexmk": {"arguments": "-pvc"}}, False),
            ({"latexmk": {"arguments": "-latexoption=-shell-escape"}}, False),
            ({"system_command": {"argv": "-jobname=mine"}}, False),
            ({"biber": {"arguments": "--output-directory=here"}}, False),
            ({"bibtex": {"arguments": "-terse"}}, True),
        ]:
            path.write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps({"tex": tex})}))
            check(path, ok)
        stock = json.loads((Path(__file__).resolve().parents[1] / "resources/snippets.json").read_text())
        assert len(stock) == 59
        for entries, ok in [(stock, True), ([], True), ([{**stock[0], "body":"{{1:bad {{2:x}} }}"}], False),
                            ([{**stock[0], "placeholder_open":"a"}], False)]:
            path.write_text(json.dumps({"tiptoptyp.settings.v1":json.dumps({"snippet_presets":entries})}))
            check(path, ok)
        print(f"PASS {len(stock)} preset snippets and invalid field rejection")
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
