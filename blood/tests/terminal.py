"""BTerm end-to-end input and lifecycle checks in an isolated Blood UI window."""
import argparse
import ast
import os
import shlex
import sys

from document import ROOT, configure, wait_for, workspace

SOURCE = "= Terminal\n\nThe editor must keep this text intact.\n"
PROFILE = {"ltex": {"enabled": False}}


def terminal(s):
    return s.post("terminal")["terminal"]


def start(s, opts):
    s.renderer("Tinymist" if opts.interactive else "PDFium")
    s.key("cmd+5")
    s.button("panel.terminal")
    s.post("await", "ttt> ", 5000)
    assert s.post("state")["pane"] == "Terminal"


def run(s, line):
    s.post("text", line)
    s.key("enter")


def shell(s, name):
    receipt = s.path.with_name(name)
    run(s, "echo $$ > " + shlex.quote(str(receipt)))
    wait_for("shell PID", lambda: receipt.exists() and receipt.stat().st_size)
    pid = int(receipt.read_text().strip())
    assert pid > 1 and pid not in (os.getpid(), s.app.pid)
    os.kill(pid, 0)
    return pid


def gone(pid):
    try:
        os.kill(pid, 0)
        return False
    except ProcessLookupError:
        return True


def panels(opts):
    with workspace("shell.typ", SOURCE, opts, profile=PROFILE) as s:
        start(s, opts)
        height = s.controls()["Terminal"]["height"]
        original = shell(s, "shell.pid")
        s.button("terminal.close")
        wait_for("off closes the PTY", lambda: terminal(s)["off"] and gone(original))
        assert "terminal.restart" in s.controls() and "terminal.close" not in s.controls()
        if opts.capture:
            s.snapshot("Terminal off")
        for _ in range(3):
            s.button("panel.problems")
            s.button("panel.terminal")
            s.key("cmd+5")
            assert s.post("state")["chrome"]["panel"] == ""
            s.key("cmd+5")
            for _ in range(30):
                assert terminal(s)["off"] and s.post("state")["chrome"]["panel"] == "Terminal"
                assert s.controls()["split.panel"]["height"] == 5
        s.button("terminal.restart")
        s.post("await", "ttt> ", 5000)
        assert s.controls()["Terminal"]["height"] == height
        first = shell(s, "restart.pid")
        assert first != original
        s.button("terminal.new")
        s.post("await", "ttt> ", 5000)
        second = shell(s, "second.pid")
        assert second != first
        s.button("terminal.1")
        assert shell(s, "first-again.pid") == first
        target = s.path.with_name("tui.txt")
        target.write_text("".join(f"line {i:02}\n" for i in range(1, 21)))
        proof = s.path.with_name("proof.txt")
        run(s, "vim -u NONE -N -n -i NONE -c 'set mouse=a' tui.txt")
        s.post("await", "line 05", 8000)
        grid = s.controls()["Terminal"]
        t = terminal(s)
        x = grid["x"] - grid["width"] / 2 + t["pad_x"] + 2.5 * t["cell_w"]
        y = grid["y"] - grid["height"] / 2 + t["pad_y"] + 4.5 * t["cell_h"]
        s.post("click", x, y)
        run(s, ":call writefile([string(getcurpos())], 'proof.txt')")
        wait_for("Vim writes cursor position", lambda: proof.exists() and proof.stat().st_size)
        line = ast.literal_eval(proof.read_text())[1]
        assert line == 5, (line, t["text"])
        if opts.capture:
            s.snapshot("Vim mouse")
        run(s, ":q!")
        s.post("await", "ttt> ", 6000)
        s.button("terminal.2")
        run(s, "exit")
        wait_for("second shell exit", lambda: terminal(s)["exited"] and gone(second))
        s.button("terminal.close")
        assert terminal(s)["count"] == 1 and shell(s, "parked.pid") == first
        s.button("terminal.close")
        wait_for("reap first shell", lambda: gone(first))
        assert s.source() == s.path.read_text() == SOURCE
    print("PASS Off, restart, 90 stable samples, two shells, Vim cursor on line 5, exit and reaping", flush=True)

def find(opts):
    filler = [f"scrollback filler {i:03}" for i in range(160)]
    lines = ["NATIVE-FIND-MARKER first", *filler, "Native-Find-Marker middle", *filler, "native-find-marker last"]
    scripts = {"search.sh": "printf '%s\\n' " + shlex.join(lines), "single.sh": "echo 'independent search result'"}
    with workspace("search.typ", SOURCE, opts, files=scripts, profile=PROFILE) as s:
        start(s, opts)
        run(s, "/bin/sh search.sh")
        s.post("await", "marker last", 5000)
        assert terminal(s)["history"] > 300
        s.post("wheel", 0, -144)
        wait_for("scroll up", lambda: "marker last" not in terminal(s)["text"])
        s.post("wheel", 0, 144)
        s.post("await", "marker last", 5000)
        s.key("cmd+f")
        query = "native-find-marker"
        s.post("text", query)

        def check(which, focused=True):
            t = terminal(s)
            assert t["query"] == query and t["matches"] == 3 and t["selected"] == which, t
            assert t["focused"] == focused and t["visible"], t
            assert s.post("state")["pane"] == ("terminal.find.query" if focused else "Terminal")
            assert "find.query" not in s.controls()

        check(0)
        if opts.capture:
            s.snapshot("Terminal scrollback search")
        for key, index in (("cmd+g", 1), ("cmd+g", 2), ("cmd+g", 0), ("cmd+shift+g", 2),
                           ("enter", 0), ("shift+enter", 2)):
            s.key(key)
            check(index)
        for button, index in (("next", 0), ("previous", 2)):
            s.button("terminal.find." + button)
            check(index)
        s.button("terminal.find.query")
        s.key("cmd+a")
        s.post("text", "absent-search-token")
        assert terminal(s)["matches"] == 0 and terminal(s)["selected"] is None
        s.key("cmd+a")
        s.post("text", query)
        check(0)
        s.button("Terminal")
        check(0, False)
        s.key("escape")
        check(0, False)
        s.key("cmd+f")
        check(0)
        for close in ["cmd+f", "escape"]:
            s.key(close)
            assert terminal(s)["overlay"] == ""
            s.key("cmd+f")
            check(0)
        s.button("terminal.new")
        s.post("await", "ttt> ", 5000)
        assert not terminal(s)["query"]
        run(s, "/bin/sh single.sh")
        s.post("await", "independent", 5000)
        s.key("cmd+f")
        s.post("text", "independent")
        assert terminal(s)["matches"] == 1
        s.button("terminal.1")
        check(0)
        s.button("terminal.2")
        assert terminal(s)["matches"] == 1 and terminal(s)["query"] == "independent"
        s.button("terminal.find.close")
        assert terminal(s)["overlay"] == ""
        s.button("terminal.close")
        check(0)
        s.button("terminal.close")
        assert s.source() == SOURCE
    print("PASS BTerm scrollback, exact wrap, query ownership, retained searches and closed pane handoff", flush=True)

def theme(opts):
    import json

    sys.path.insert(0, str(ROOT / "scripts"))
    from desktop_ui_terminal_theme import PROBE_SOURCE

    def light(rgb):
        return 2126 * rgb[0] + 7152 * rgb[1] + 722 * rgb[2] >= 128 * 10000

    with workspace("colors.typ", SOURCE, opts, files={"color-check.py": PROBE_SOURCE},
                   profile={**PROFILE, "interface_theme": "Light"}) as s:
        start(s, opts)
        path = s.path.with_name("receipt.json")

        def receipt():
            if not path.exists():
                return {}
            r = json.loads(path.read_text())
            assert not r["error"], r["error"]
            return r

        run(s, "exec " + shlex.join([sys.executable, "-u", "color-check.py", path.name]))
        wait_for("First PTY burst with 258 palette replies", lambda: receipt().get("startup"), 15)
        initial = receipt()["startup"]
        assert initial["scheme"] == 2 and light(initial["colors"]["11"]) and initial["palette_count"] == 256
        assert receipt()["updates"] == []
        pid = receipt()["pid"]
        print("PASS 256 ANSI colors, foreground, background and light scheme on first PTY burst", flush=True)
        for i, name in enumerate(["catppuccin-mocha", "gruvbox-dark"], 1):
            s.trigger("window.theme")
            wait_for("Theme picker", lambda: s.menu_open("Window theme"))
            s.post("text", name)
            s.key("enter")
            wait_for("Theme applied", lambda: s.focused("colors.typ"))
            wait_for(name + " palette notification", lambda: len(receipt()["updates"]) == i
                     and receipt()["updates"][-1]["complete"], 8)
            last = receipt()["updates"][-1]
            assert last["scheme"] == 1 and not light(last["colors"]["11"]), last
        assert receipt()["updates"][0]["colors"] != receipt()["updates"][1]["colors"]
        for _ in range(30):
            assert terminal(s)["count"] == 1 and len(receipt()["updates"]) == 2
        s.button("terminal.close")
        wait_for("theme probe reaped", lambda: gone(pid))
        assert s.source() == SOURCE
    print("PASS light to dark, same-mode switch, exactly two palette updates and terminal Off", flush=True)

def load(opts):
    import json

    # Reuse the bounded 8-second producer from the frozen desktop journey.
    tree = ast.parse((ROOT / "scripts/test-desktop-ui.py").read_text())
    fn, = [n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef) and n.name == "terminal_load"]
    script, = [node.value for node in ast.walk(fn) if isinstance(node, ast.Constant)
               and isinstance(node.value, str) and node.value.startswith("import json, os, shutil, sys, time\n")]
    with workspace("typing.typ", SOURCE, opts, files={"load.py": script}, profile=PROFILE) as s:
        start(s, opts)
        text = SOURCE
        for hz in (30, 60):
            s.button("terminal.new")
            s.post("await", "ttt> ", 5000)
            begin = s.path.with_name(f"start-{hz}.json")
            end = s.path.with_name(f"end-{hz}.json")
            run(s, "exec " + shlex.join([sys.executable, "-u", "load.py", str(hz), begin.name, end.name]))
            wait_for("Load starts", lambda: begin.exists() and begin.stat().st_size)
            pid = json.loads(begin.read_text())["pid"]
            s.post("await", "task 00 frame", 5000)
            s.select(len(text))
            before = terminal(s)["text"]
            for i, ch in enumerate("Smooth typing under load", 1):
                s.post("text", ch)
                text += ch
                if i % 8 == 0:
                    assert s.source() == text and s.selection() == [len(text), 0]
                    assert s.post("state")["pane"] == "source"
            wait_for("Terminal keeps advancing during typing", lambda: terminal(s)["text"] != before)
            assert not end.exists()
            wait_for("Load completes", lambda: end.exists() and end.stat().st_size, 15)
            result = json.loads(end.read_text())
            assert result["pid"] == pid and result["frames"] > 1 and result["rate"] == hz
            s.button("terminal.close")
            wait_for("Load reaped", lambda: gone(pid))
            assert terminal(s)["count"] == 1 and s.source() == text and s.selection() == [len(text), 0]
            print("PASS exact typing at requested", hz, "Hz,", result["frames"], "producer frames over",
                  round(result["seconds"], 2), "seconds", flush=True)
        s.key("cmd+5")
        s.restore()


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    panels(options)
    find(options)
    theme(options)
    load(options)
