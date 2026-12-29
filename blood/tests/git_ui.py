"""Exercise Git through the hidden desktop control channel and a private origin."""
import argparse
import hashlib
import os
from pathlib import Path
import signal
import subprocess
import tempfile

from desktop import EVIDENCE, ROOT, Session


def run():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/tiptoptyp-dev")
    parser.add_argument("--interactive", action="store_true")
    args = parser.parse_args()
    executable = args.binary.resolve()
    renderer = "tinymist" if args.interactive else "pdfium"
    print("Build", hashlib.sha256(executable.read_bytes()).hexdigest(), renderer, flush=True)
    EVIDENCE.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory() as temp, (EVIDENCE / f"git-ui-{renderer}.log").open("w") as log:
        base = Path(temp).resolve()
        root = base / "project"
        root.mkdir()
        path = root / "main.typ"
        other = root / "other.typ"
        original = "= Chapter\n\nAlpha\nBeta\nGamma\nDelta\n" + "".join(f"Paragraph {i}.\n\n" for i in range(80))
        path.write_text(original)
        other.write_text("Second tab\n")
        env = {k:v for k,v in os.environ.items() if not k.startswith("GIT_")}
        env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_CEILING_DIRECTORIES=str(base),
                   GIT_TERMINAL_PROMPT="0", TIPTOPTYP_UI_TRACE="1")
        remote = base / "remote.git"
        def git(*args, cwd=root):
            return subprocess.check_output(["git",*args], cwd=cwd, env=env, timeout=8)
        git("init","--bare","--initial-branch=main",remote)
        app = subprocess.Popen(
            [executable, "drive", "--interactive" if args.interactive else "--pdfium", path],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, stderr=log, start_new_session=True, env=env)
        s = Session(app, path)
        def status():
            reply = s.post("wait","git",12000)["git"]
            assert not reply["error"], reply
            return reply
        def command(name):
            s.post("command","git."+name)
        def field(name, value):
            s.post("focus",name)
            s.post("key","cmd+a")
            s.post("text",value)
        try:
            assert s.post("wait","preview",12000)["preview"]["renderer"].lower() == renderer
            assert not status()["branch"]
            command("setup")
            assert s.focused("Set up Git")
            field("author","Test Editor")
            field("email","editor@example.invalid")
            field("origin",str(remote))
            s.post("button","Create repository")
            report = status()
            assert report["branch"] == "main" and sorted(report["working"]) == ["main.typ","other.typ"], report
            assert git("config","--local","user.name").strip() == b"Test Editor"
            assert git("remote","get-url","origin").strip() == os.fsencode(remote)
            command("setup")
            assert s.focused("Configure Git")
            field("author","Cancelled")
            s.post("button","Cancel")
            assert git("config","--local","user.name").strip() == b"Test Editor"
            command("select")
            assert s.menu_open("Choose a Git file") and not s.post("state")["modal"]
            s.post("button","menu.item.other.typ")
            assert s.menu_open("other.typ")
            assert s.post("menu")["menu"]["selected"] == "compare"
            s.post("key","escape")
            assert s.focused("main.typ") and not status()["staged"]
            command("stage")
            assert s.menu_open("Choose a Git file")
            s.post("button","menu.item.other.typ")
            assert status()["staged"] == ["other.typ"]
            command("unstage")
            s.post("key","enter")
            assert not status()["staged"]
            print("PASS Git file menu, cancellation, single-file stage and unstage", flush=True)
            command("stage_all")
            assert len(status()["staged"]) == 2
            command("unstage_all")
            assert not status()["staged"]
            command("commit")
            assert not s.post("state")["modal"] and s.post("state")["pane"] == "git.message"
            assert len(s.post("windows")["windows"]) == 1
            field("git.message","First checkpoint")
            assert next(h for h in s.post("controls")["controls"] if h["name"] == "git.submit")["hint"] == "Stage & commit all · 2"
            s.post("button","git.submit")
            assert not status()["working"]
            command("push")
            s.post("button","Push")
            assert status()["upstream"] == "origin/main"
            assert git("show","HEAD:main.typ",cwd=remote).decode() == original
            print("PASS Git setup, cancel, stage all, unstage all, commit, push and tracking",flush=True)
            edited = original.replace("Alpha","New Alpha 🍃").replace("Gamma\n","").replace("Paragraph 75.\n","New last change\nParagraph 75.\n")
            s.post("focus","source")
            s.post("key","cmd+a")
            s.post("text",edited)
            report = status()
            assert len(report["hunks"]) == 3,report
            def click(name):
                items = s.post("controls")["controls"]
                matches = [v for v in items if v["name"] == name]
                assert len(matches) == 1, (name,[i["name"] for i in items])
                s.post("click",matches[0]["x"],matches[0]["y"])
            s.post("select",0,0)
            click("git.marker.0")
            assert s.post("chunk")["chunk"]["index"] == 0
            click("chunk.open")
            assert s.post("state")["compare"] and status()["comparing"]
            s.post("select",0,0)
            command("next_hunk")
            assert s.post("state")["selection"][0] == edited.index("New Alpha")
            click("git.stage_hunk")
            assert status()["staged"] == [path.name]
            assert git("show",":main.typ").decode() == original.replace("Alpha","New Alpha 🍃")
            assert path.read_text() == original
            click("git.unstage_hunk")
            assert not status()["staged"]
            command("revert_hunk")
            assert len(status()["hunks"]) == 2
            s.post("key","cmd+z")
            assert s.post("source")["source"] == edited
            assert len(status()["hunks"]) == 3
            print("Comparison",s.post("snapshot")["path"],flush=True)
            click("git.previous_hunk")
            assert s.post("state")["selection"][0] >= edited.index("New last change")
            s.post("key","escape")
            assert not s.post("state")["compare"]
            assert not status()["comparing"]
            command("compare")
            assert status()["comparing"]
            click("compare.close")
            assert not status()["comparing"]
            command("refresh")
            s.post("open",str(other))
            assert not status()["hunks"]
            s.post("open",str(path))
            assert len(status()["hunks"]) == 3
            s.save(edited)
            assert status()["working"] == ["main.typ"]
            command("revert")
            s.post("button","Cancel")
            assert path.read_text() == edited
            command("revert")
            s.post("button","Revert")
            assert not status()["working"]
            assert path.read_text() == s.post("source")["source"] == original
            print("PASS live comparison, navigation, stage/unstage unsaved hunk, revert, undo, tab switch, saved revert",flush=True)
            s.post("quit")
            assert app.wait(timeout=8) == 0
        finally:
            if app.poll() is None:
                os.killpg(app.pid, signal.SIGTERM)
                app.wait(timeout=6)


if __name__ == "__main__":
    run()
