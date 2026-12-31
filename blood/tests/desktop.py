"""Exercise the Blood UI controls in offscreen windows."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import signal
import select
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / ".tiptoptyp" / "blood"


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

    def post(self, action, *args):
        if self.app.poll() is not None:
            raise RuntimeError(f"App exited with {self.app.returncode}")
        self.app.stdin.write(json.dumps([action, *args]) + "\n")
        self.app.stdin.flush()
        deadline = 15
        if action == "wait" and len(args) == 2 and str(args[1]).isdigit():
            deadline = max(deadline, min(int(args[1]) / 1000, 300) + 2)
        if not select.select([self.app.stdout], [], [], deadline)[0]:
            raise RuntimeError(f"Timed out waiting for {action} reply")
        line = self.app.stdout.readline()
        if not line:
            raise RuntimeError(f"App exited during {action} with {self.app.poll()}")
        result = json.loads(line)
        assert not result["active"] and result["isolated"], result
        if not result["ok"]:
            raise RuntimeError(f"Native {action} failed: {result['error']}")
        return result

    def key(self, code, flags="none"):
        self.post("key", code, flags)

    def focused(self, title, *, visible_only=False):
        rows = self.post("windows")["windows"]
        assert all(row["hidden"] for row in rows)
        return any(title in row["title"] and (visible_only or row["focused"]) for row in rows)

    def menu_open(self, title):
        windows = self.post("windows")["windows"]
        assert all(row["hidden"] for row in windows)
        return any(row["focused"] and row.get("menu") == title for row in windows)

    def checked_copy(self, expected, key=8):
        self.key(key, "cmd")
        assert self.post("clipboard")["clipboard"] == expected

    def save(self, expected):
        # Save All writes literal bytes. The Command-S format transaction has
        # its own persisted-source and Undo assertions in formatting.py.
        self.post("command", "file.save_all")
        def saved():
            if self.app.poll() is not None:
                raise RuntimeError(f"App exited with {self.app.returncode}")
            return self.path.read_text() == expected
        wait_for("saved source bytes", saved, 5)
        assert self.post("wait", "save", 10000)["saved"]

    def editing(self):
        original = self.path.read_text()
        self.key(0, "cmd")
        self.post("text", "Blood café")
        self.save("Blood café")
        self.key(6, "cmd")
        self.save(original)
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

    def command(self, title):
        self.key(35, "cmd+shift")
        wait_for("command palette",lambda: self.menu_open("Commands"))
        self.post("text", title)
        self.key(36)
        wait_for("palette dismissal",lambda: not self.menu_open("Commands"))

    def vim(self):
        self.key(0, "cmd")
        self.post("text", "alpha beta gamma")
        self.save("alpha beta gamma")
        self.command("Toggle Vim Mode")
        self.post("text", "ggwciw")
        self.post("text", "delta")
        self.key(53)
        self.save("alpha delta gamma")
        self.post("text", "u")
        self.save("alpha beta gamma")
        self.key(15, "ctrl")
        self.save("alpha delta gamma")
        self.post("text", "gg/gamma")
        self.key(36)
        self.post("text", "dw:w")
        self.key(36)
        wait_for("Vim write",lambda: self.path.read_text() == "alpha delta ")
        self.post("text", "gg0veydiwP")
        self.save("alpha delta ")
        for direction, target in [
            ("h", "rail.0"), ("j", "rail.1"), ("l", "source"),
            ("j", "Problems"), ("k", "source"), ("l", "preview"), ("h", "source"),
        ]:
            self.key(13, "ctrl")
            self.key({"h":4, "j":38, "k":40, "l":37}[direction])
            wait_for(f"Vim focus on {target}", lambda: self.post("state")["pane"] == target)
        self.command("Toggle Vim Mode")

    def vim_mappings(self):
        bindings = {"insert:jk": "<Esc>", "normal:H": "0", "normal:<C-w>s": "<C-w>h"}
        self.key(43, "cmd")
        wait_for("settings window", lambda: self.focused("Settings", visible_only=True))
        self.key(0, "cmd")
        self.post("text", "vim_key_bindings")
        self.key(36)
        self.key(0, "cmd")
        wait_for("mapping editor", lambda: self.post("settings")["focus"] == "settings.value.vim_key_bindings")
        self.post("text", json.dumps(bindings, separators=(",", ":")))
        self.key(36, "cmd")
        assert self.focused("Settings"), self.post("windows")
        file = self.path.parent / "profile/app.ron"

        def modified():
            return file.exists() and json.loads(json.loads(file.read_text())["tiptoptyp.settings.v1"]).get("vim_key_bindings") == bindings

        wait_for("mapped Vim keys", modified)
        self.key(13, "cmd")
        wait_for("settings closed", lambda: not self.focused("Settings", visible_only=True))
        self.key(0, "cmd")
        self.post("text", "word")
        self.save("word")
        self.command("Toggle Vim Mode")
        self.post("text", "A!jkHx")
        self.save("ord!")
        self.post("text", "Aj")
        wait_for("literal after mapping timeout", lambda: self.path.read_text() == "ord!j")
        self.key(53)
        self.key(13, "ctrl")
        self.post("text", "s")
        self.trace("ui.vim.focus target=rail.0")
        self.key(13, "ctrl")
        self.post("text", "l")
        self.trace("ui.vim.focus target=source")
        self.command("Toggle Vim Mode")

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
        self.checked_copy("A" + source, key=7)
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

    def terminal(self):
        def report():
            return self.post("terminal")["terminal"]

        def output(needle):
            return self.post("await", needle, 5000)["terminal"]

        def run(line):
            self.post("text", line)
            self.post("key", "enter")

        def foreground():
            run("sh -c 'printf \"worker-%s\\n\" \"$$\"; exec sleep 30'")
            wait_for("foreground child", lambda: re.search(r"worker-\d+", report()["text"]))
            return int(re.findall(r"worker-(\d+)", report()["text"])[-1])

        def gone(pid):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return True
            return False

        before = self.post("source")["source"]
        assert report()["count"] == 0
        self.post("key", "ctrl+backtick")
        first = output("ttt> ")
        assert first["rows"] > 1 and first["columns"] >= 40
        assert self.post("state")["window"]["responder"] == "Terminal"
        run("pwd")
        output(str(self.path.parent.resolve()))
        run(r"""printf '\033[1;34m%s-%d\033[0m 漢字 🍎\n' Shell 41""")
        output("Shell-41 漢字 🍎")
        self.post("key", "cmd+f")
        self.post("text", "sHELl-41")
        wait_for("case-insensitive shell search", lambda: report()["matches"] == 1)
        self.post("key", "cmd+g")
        self.post("key", "shift+cmd+g")
        self.post("button", "terminal.new")
        second = output("ttt> ")
        assert second["id"] != first["id"] and second["count"] == 2
        assert not second["query"] and "Shell-41" not in second["text"]
        self.post("button", "terminal.1")
        assert report()["query"] == "sHELl-41"
        self.post("key", "esc")
        self.post("key", "cmd+a")
        self.post("key", "cmd+c")
        assert "Shell-41 漢字 🍎" in self.post("clipboard")["clipboard"]
        self.post("key", "cmd+5")
        assert not self.post("state")["chrome"]["panel"]
        self.post("key", "cmd+5")
        assert report()["id"] == first["id"]
        self.post("key", "cmd+alt+5")
        wait_for("full height grid", lambda: report()["rows"] > first["rows"])
        self.post("key", "cmd+alt+5")
        wait_for("restored grid", lambda: report()["rows"] == first["rows"])
        self.post("button", "terminal.2")
        self.post("paste", "echo nope\necho unsafe")
        assert report()["overlay"] == "paste"
        self.post("key", "esc")
        assert "unsafe" not in report()["text"]
        self.post("paste", "echo pasted'42'\n")
        self.post("key", "enter")
        output("pasted42")
        pid = foreground()
        self.post("key", "ctrl+c")
        wait_for("interrupt foreground job", lambda: gone(pid))
        self.post("key", "ctrl+d")
        wait_for("completed shell", lambda: report()["exited"])
        assert "pasted42" in report()["text"]
        self.post("button", "terminal.restart")
        restarted = output("ttt> ")
        assert restarted["id"] != second["id"] and "pasted42" not in restarted["text"]
        pid = foreground()
        self.post("button", "terminal.close")
        wait_for("reaped job", lambda: gone(pid))
        assert report()["id"] == first["id"]
        self.post("button", "terminal.close")
        assert report()["count"] == 0
        self.post("key", "ctrl+backtick")
        assert self.post("source")["source"] == before
        assert self.post("state")["window"]["responder"] == "source"

    def toolbar(self):
        def hit(name):
            boxes = self.post("controls")["controls"]
            point = next(item for item in boxes if item["name"] == name)
            self.post("click", point["x"], point["y"])

        self.post("resize", 740, 580)
        hit("view.layout")
        wait_for("Layout picker", lambda: self.menu_open("Layout"))
        self.post("text", "Code view")
        self.post("key", "enter")
        assert self.post("state")["chrome"]["layout"] == "Code"
        self.post("key", "cmd+3")
        self.post("resize", 1350, 800)
        hit("application.command_palette")
        wait_for("command palette from the toolbar", lambda: self.menu_open("Commands"), 4)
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
        # A coordinated replacement can precede the write receipt. Busy tabs reject close.
        assert self.post("wait", "save", 10000)["saved"]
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
        self.post("button", "Add")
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
        assert self.focused("Settings"), self.post("windows")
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
        assert self.post("wait", "export", 12000)["exported"]
        wait_for("explicit PDF export", lambda: target.is_file() and target.read_bytes().startswith(b"%PDF-"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/tiptoptyp-dev")
    parser.add_argument("--only", action="append", choices=["editing", "tabs", "find_replace", "language", "pdf_output", "explorer", "toolbar", "folding", "snippets", "vim", "vim_mappings", "library", "terminal", "profile"])
    parser.add_argument("--interactive", action="store_true")
    args = parser.parse_args()
    EVIDENCE.mkdir(exist_ok=True, parents=True)
    executable = args.binary.resolve()
    print("Build", hashlib.sha256(executable.read_bytes()).hexdigest(), flush=True)
    with tempfile.TemporaryDirectory(dir=EVIDENCE) as work, (EVIDENCE / "desktop.log").open("w") as log:
        path = Path(work) / "journey.typ"
        path.write_text("Initial document\n")
        app = subprocess.Popen(
            [executable, "drive", "--autosave", "--data-dir", Path(work) / "profile", *([] if args.interactive else ["--pdfium"]), path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, stderr=log, start_new_session=True,
            env={**os.environ, "TIPTOPTYP_UI_TRACE":"1","GIT_CEILING_DIRECTORIES":str(EVIDENCE.resolve()), "GIT_CONFIG_GLOBAL":os.devnull, "GIT_CONFIG_NOSYSTEM":"1"},
        )
        try:
            session = Session(app, path)
            wait_for("Blood UI editor window", lambda: session.focused(path.name, visible_only=True))
            wait_for("Blood UI focus", lambda: session.focused(path.name))
            preview = session.post("wait", "preview", 12000)["preview"]
            assert preview["renderer"] == ("Tinymist" if args.interactive else "PDFium")
            session.trace("tinymist.painted" if args.interactive else "pdf.painted")
            session.trace("ui.window.headless backend=BloodUI")
            print("Renderer", "Tinymist" if args.interactive else "PDFium", flush=True)
            for name in args.only or ["editing", "tabs", "find_replace", "language", "pdf_output", "explorer", "toolbar", "folding", "snippets", "vim", "vim_mappings", "library", "terminal", "profile"]:
                getattr(session, name)()
                print(f"PASS {name}", flush=True)
            session.key(12, "cmd")
            assert app.wait(timeout=6) == 0
            state = Path(work) / "profile/app.ron"
            assert state.is_file()
            data = json.loads(state.read_text())
            layouts = json.loads(data["tiptoptyp.document_windows"])
            # Foundation may return /tmp for a checkout under /private/tmp.
            active = layouts[0]["active_file"]
            assert Path(active).is_absolute() and path.samefile(active), (active, path)
            assert layouts[0]["documents"] == [active]
            subprocess.run([executable, "--check-settings", state], timeout=5, check=True)
            if not args.only or "profile" in args.only:
                assert layouts[0]["preview_file"] == active
                app = subprocess.Popen(
                    [executable, "drive", "--autosave", "--data-dir", state.parent], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, stderr=log,
                    start_new_session=True, env={**os.environ, "TIPTOPTYP_UI_TRACE":"1","GIT_CEILING_DIRECTORIES":str(EVIDENCE.resolve()), "GIT_CONFIG_GLOBAL":os.devnull, "GIT_CONFIG_NOSYSTEM":"1"},
                )
                restored = Session(app, path)
                wait_for("restored Blood UI window", lambda: restored.focused(path.name, visible_only=True))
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
