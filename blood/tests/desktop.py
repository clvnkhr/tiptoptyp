"""Send guarded macOS input to disposable Blood windows and verify effects."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import re
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / ".tiptoptyp" / "blood"
DRIVER = ROOT / ".tiptoptyp" / "desktop-ui-tests" / "desktop-ui-driver"


def wait_for(description, predicate, timeout=10):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if predicate():
            return
        time.sleep(0.08)
    raise AssertionError(f"Timed out waiting for {description}")


class Session:
    def __init__(self, app, path):
        self.app = app
        self.path = path
        self.last = None

    def post(self, action, *args):
        if self.app.poll() is not None:
            raise RuntimeError(f"App exited with {self.app.returncode}")
        result = subprocess.run(
            [DRIVER, action, str(self.app.pid), *map(str, args)],
            text=True, capture_output=True, timeout=15,
        )
        if action == "windows" and result.returncode and self.app.poll() is None and (
            "target process is not running" in result.stderr or "cannot inspect native windows" in result.stderr
        ):
            return {"windows": []}
        if result.returncode:
            raise RuntimeError(f"Native {action} failed: {result.stderr.strip()}")
        return json.loads(result.stdout) if result.stdout.strip().startswith("{") else {}

    def key(self, code, flags="none"):
        self.post("key", code, flags)

    def focused(self, title, *, visible_only=False):
        rows = self.post("windows")["windows"]
        if self.last != rows:
            print("windows", rows, flush=True)
            self.last = rows
        return any(
            title in row.get("AXTitle", "") and (visible_only or (row.get("AXMain") and self.post("foreground")["pid"] == self.app.pid))
            for row in rows
        )

    def save(self, expected):
        self.key(1, "cmd")
        def saved():
            if self.app.poll() is not None:
                raise RuntimeError(f"App exited with {self.app.returncode}")
            return self.path.read_text() == expected
        wait_for("saved source bytes", saved, 5)

    def editing(self):
        self.key(0, "cmd")
        self.post("text", "Blood café")
        self.save("Blood café")
        self.key(6, "cmd")
        self.save("Initial document\n")
        self.key(6, "cmd+shift")
        self.save("Blood café")
        self.key(0, "cmd")
        self.post("text", "(")
        self.save("(Blood café)")
        self.key(0, "cmd")
        self.key(44, "cmd")
        self.save("// (Blood café)")
        self.key(44, "cmd")
        self.save("(Blood café)")

    def trace(self, marker):
        wait_for(marker, lambda: marker in (EVIDENCE / "desktop.log").read_text())

    def language(self):
        self.trace("language.open tinymist")
        text = "#let x=(1,2,3)\n"
        self.key(0, "cmd")
        self.post("text", text.rstrip())
        self.key(36)
        self.save(text)
        self.key(3, "alt+shift")
        self.trace("language.reply tinymist textDocument/formatting")
        self.save("#let x = (1, 2, 3)\n")
        self.key(6, "cmd")
        self.save(text)

    def find_replace(self):
        text = "café 9, Cafe 2, café 3"
        self.key(0, "cmd")
        self.post("text", text)
        self.save(text)
        self.key(3, "cmd+alt")
        self.key(0, "cmd")
        self.post("text", r"café (\d)")
        self.key(7, "cmd+alt")
        self.key(48)
        self.key(0, "cmd")
        self.post("text", "item-$1")
        self.key(36, "cmd+alt+shift")
        self.key(53)
        self.save("item-9, Cafe 2, item-3")
        self.key(6, "cmd")
        self.save(text)

    def snippets(self):
        self.key(0, "cmd")
        self.post("text", "mk")
        self.key(48)
        self.save("$x$")
        self.key(53)
        self.post("text", "sum")
        self.key(48)
        self.save("$sum_(i=1)^(n) a_i$")
        self.post("text", "j")
        self.save("$sum_(j=1)^(n) a_j$")
        self.key(48)
        self.post("text", "0")
        self.save("$sum_(j=0)^(n) a_j$")
        self.key(48, "shift")
        self.post("text", "k")
        self.save("$sum_(k=0)^(n) a_k$")
        self.key(6, "cmd")
        self.save("$sum_(j=0)^(n) a_j$")
        self.key(0, "cmd")
        self.post("text", "h1")
        self.key(48)
        self.post("text", "Title here")
        self.key(48)
        self.post("text", "body")
        self.save("= Title here\nbody")

    def folding(self):
        source = "= First 🍎\nfirst body\n= Second\nsecond body"
        self.key(0, "cmd")
        for i, line in enumerate(source.splitlines()):
            if i:
                self.key(36)
            self.post("text", line)
        self.save(source)
        self.key(37, "cmd+alt+shift")
        self.trace("ui.editor.folded count=2")
        self.key(126, "cmd")
        self.post("text", "A")
        self.save("A" + source)
        self.key(0, "cmd")
        self.key(7, "cmd")
        self.save("")
        self.key(6, "cmd")
        self.save("A" + source)
        self.key(6, "cmd")
        self.save(source)
        self.key(37, "cmd+alt+shift")
        self.key(14, "cmd+alt+shift")
        self.key(125, "cmd")
        self.post("text", " after")
        self.save(source + " after")

    def toolbar(self):
        trace = (EVIDENCE / "desktop.log").read_text()
        marker = re.search(r"ui\.control\.application\.command_palette x=([\d.]+) y=([\d.]+)", trace)
        assert marker, "missing app toolbar bounds"
        self.post("click", *marker.groups())
        wait_for("command palette from the toolbar", lambda: self.focused("Commands", visible_only=True), 4)
        self.post("text", "New document")
        self.key(36)
        wait_for("new document from palette", lambda: self.focused("Untitled-"))
        self.key(13, "cmd")
        wait_for("original window", lambda: self.focused(self.path.name))

    def explorer(self):
        other = self.path.parent / "other.typ"
        other.write_text("secondary")
        self.key(15, "cmd+alt+shift")
        self.key(14, "cmd+alt")
        self.post("text", "other.typ")
        self.key(36)
        wait_for("Explorer result", lambda: self.focused(other.name))
        self.key(0, "cmd")
        self.post("text", "other edits")
        self.key(48, "ctrl+shift")
        wait_for("previous owner", lambda: self.focused(self.path.name))
        self.key(0, "cmd")
        self.post("text", "first edits")
        wait_for("independent saves", lambda: other.read_text() == "other edits" and self.path.read_text() == "first edits")
        self.key(48, "ctrl")
        self.key(13, "cmd")
        wait_for("return to original", lambda: self.focused(self.path.name))

    def library(self):
        store = self.path.parent / "profile/app.ron"

        def field(key):
            if not store.exists():
                return None
            return json.loads(json.loads(store.read_text())["tiptoptyp.settings.v1"]).get(key)

        def search(name):
            self.key(43, "cmd")
            wait_for("settings window", lambda: self.focused("Settings", visible_only=True))
            self.key(0, "cmd")
            self.post("text", name)
            self.key(36)

        search("library.snippets.new")
        wait_for("snippet form", lambda: self.focused("Add snippet", visible_only=True))
        self.key(0, "cmd")
        self.post("text", "journeytest")
        self.key(36)
        wait_for("stored snippet",lambda: (field("snippets") or [{}])[0].get("prefix") == "journeytest")
        self.key(13, "cmd")
        wait_for("return from library", lambda: not self.focused("Settings", visible_only=True))
        self.key(0, "cmd")
        self.post("text", "journeytest")
        self.key(48)
        self.save("text")
        self.key(53)
        search("library.templates.new")
        wait_for("template form",lambda: self.focused("Document template",visible_only=True))
        self.key(0, "cmd")
        self.post("text","New Journey")
        self.key(36)
        wait_for("template persistence",lambda: (field("templates") or [{}])[-1].get("name") == "New Journey")
        self.key(13, "cmd")
        wait_for("return from templates", lambda: not self.focused("Settings", visible_only=True))

    def profile(self):
        file = self.path.parent / "profile/app.ron"

        def stored(key, value):
            if not file.exists():
                return False
            envelope = json.loads(file.read_text())
            return json.loads(envelope["tiptoptyp.settings.v1"]).get(key) == value

        self.key(45, "cmd+alt")
        wait_for("line number toggle", lambda: stored("line_numbers", False))
        self.key(43, "cmd")
        self.post("text", "auto_save_delay_ms")
        self.key(36)
        self.key(0, "cmd")
        self.post("text", "1250")
        self.key(36)
        wait_for("settings search and edit", lambda: stored("auto_save_delay_ms", 1250))
        self.key(13, "cmd")
        wait_for("settings closed",lambda: not self.focused("Settings", visible_only=True))
        self.key(35, "cmd+alt")

    def tabs(self):
        self.key(45, "cmd")
        wait_for("untitled tab", lambda: self.focused("Untitled-"))
        self.key(48, "ctrl+shift")
        wait_for("first tab", lambda: self.focused(self.path.name))
        self.key(48, "ctrl")
        wait_for("second tab", lambda: self.focused("Untitled-"))
        self.key(13, "cmd")
        wait_for("remaining document", lambda: self.focused(self.path.name))

    def pdf_output(self):
        target = self.path.with_suffix(".pdf")
        assert not target.exists(), "automatic preview wrote adjacent PDF"
        self.key(15, "cmd")
        wait_for("explicit PDF export", lambda: target.is_file() and target.read_bytes().startswith(b"%PDF-"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/tiptoptyp-dev")
    parser.add_argument("--only", action="append", choices=["editing", "tabs", "find_replace", "language", "pdf_output", "explorer", "toolbar", "folding", "snippets", "library", "profile"])
    parser.add_argument("--interactive", action="store_true")
    args = parser.parse_args()
    EVIDENCE.mkdir(exist_ok=True, parents=True)
    if not DRIVER.exists():
        DRIVER.parent.mkdir(exist_ok=True, parents=True)
        subprocess.run(["swiftc", ROOT / "scripts/desktop-ui-driver.swift", "-o", DRIVER], check=True)
    subprocess.run([DRIVER, "preflight"], check=True)
    executable = args.binary.resolve()
    print("Build", hashlib.sha256(executable.read_bytes()).hexdigest(), flush=True)
    with tempfile.TemporaryDirectory(dir=EVIDENCE) as work, (EVIDENCE / "desktop.log").open("w") as log:
        path = Path(work) / "journey.typ"
        path.write_text("Initial document\n")
        app = subprocess.Popen(
            [executable, "--data-dir", Path(work) / "profile", *([] if args.interactive else ["--pdfium"]), path], stdout=log, stderr=log, start_new_session=True,
            env={**os.environ, "TIPTOPTYP_UI_TRACE":"1"},
        )
        try:
            session = Session(app, path)
            wait_for("native editor window", lambda: session.focused(path.name, visible_only=True))
            session.post("activate")
            wait_for("native focus", lambda: session.focused(path.name))
            session.trace("web.painted" if args.interactive else "pdf.painted")
            session.trace("ui.window.key window=1")
            print("Renderer", "Tinymist" if args.interactive else "PDFium", flush=True)
            for name in args.only or ["editing", "tabs", "find_replace", "language", "pdf_output", "explorer", "toolbar", "folding", "snippets", "library", "profile"]:
                getattr(session, name)()
                print(f"PASS {name}", flush=True)
            session.key(12, "cmd")
            assert app.wait(timeout=6) == 0
            state = Path(work) / "profile/app.ron"
            assert state.is_file()
            data = json.loads(state.read_text())
            layouts = json.loads(data["tiptoptyp.document_windows"])
            assert layouts[0]["active_file"] == str(path)
            assert layouts[0]["documents"] == [str(path)]
            subprocess.run([executable, "--check-settings", state], timeout=5, check=True)
            if not args.only or "profile" in args.only:
                assert layouts[0]["preview_file"] == str(path)
                app = subprocess.Popen(
                    [executable, "--data-dir", state.parent], stdout=log, stderr=log,
                    start_new_session=True, env={**os.environ, "TIPTOPTYP_UI_TRACE":"1"},
                )
                restored = Session(app, path)
                wait_for("restored native window", lambda: restored.focused(path.name, visible_only=True))
                restored.post("activate")
                wait_for("restored window focus", lambda: restored.focused(path.name))
                restored.key(12, "cmd")
                assert app.wait(timeout=6) == 0
                saved = json.loads(state.read_text())
                assert json.loads(saved["tiptoptyp.document_windows"]) == layouts
                assert json.loads(saved["tiptoptyp.settings.v1"])["auto_save_delay_ms"] == 1250
                print("PASS session restore", flush=True)
        finally:
            if app.poll() is None:
                os.killpg(app.pid, signal.SIGTERM)
                app.wait(timeout=5)


if __name__ == "__main__":
    main()
