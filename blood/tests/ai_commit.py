"""Commit suggestions against a real disposable Git index and a loopback model."""

import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import tempfile
import time

from ai_fixture import SENSITIVE, provider
from scroll_tracks import tracks, drag
from ai_edits import sent, snap
from repository import (
    NAME,
    PROOF,
    CHAPTER,
    MAIN,
    PROFILE,
    configure,
    opened,
    create_example,
    git_environment,
    wait_for,
)


@contextmanager
def repo(o, extra_env, setup=None, **profile):
    with tempfile.TemporaryDirectory(prefix="ttt draft ") as tmp:
        base = Path(tmp).resolve()
        root = base / NAME
        env = git_environment(base)
        git = create_example(base, env)
        if setup:
            setup(git, root)
        prefs = {**PROFILE, "ai_provider": "OpenAI", **profile}
        if prefs["ai_provider"] is None:
            del prefs["ai_provider"]
        (base / "prefs").mkdir()
        (base / "prefs/app.ron").write_text(
            json.dumps({"tiptoptyp.settings.v1": json.dumps(prefs)})
        )
        style = "blood-light" if o.interactive else "blood-dark"
        with opened(
            root / "main.typ",
            o,
            base,
            env={**env, **extra_env},
            extra=("--ui-theme", style),
        ) as s:
            s.renderer("Tinymist" if o.interactive else "PDFium")
            s.post("resize", 1220, 799)
            s.post("wait", "git", 12000)
            yield s, git, root


def draft(s):
    return s.post("commit-draft")["draft"]


def phase(s, name):
    wait_for("Git suggestion " + name, lambda: draft(s)["phase"] == name)


def click(s, name):
    h = s.controls()[name]
    s.post("window", "click", "editor", h["x"], h["y"])


def enter(s, api, output, *, delay=False, retry=False, status=200, pointer=False):
    count = len(api.calls)
    release = api.queue(output, delay=delay, status=status)
    if retry:
        click(s, "git.ai.retry")
    elif pointer:
        click(s, "git.message")
    else:
        s.trigger("git.commit")
    wait_for("one model request", lambda: len(api.calls) == count + 1)
    phase(s, "waiting" if delay else "error" if status != 200 else "review")
    assert s.post("state")["pane"] == "git.message" and s.source() == MAIN
    assert len(s.post("windows")["windows"]) == 1
    assert "git.submit" not in s.controls() and draft(s)["bytes"] == 0
    return release


def staged(o, api):
    def setup(git, root):
        (root / PROOF).write_text("=== Duality\n" + SENSITIVE + "\n")
        (root / CHAPTER).write_text("== Initial data\n\nChoose compact data.\n")
        git("add", CHAPTER)
        (root / CHAPTER).write_text(SENSITIVE)
        (root / ".env").write_text(SENSITIVE)
        (root / "secret.txt").write_text(SENSITIVE)
        (root / "local.toml").write_text('API_KEY="' + SENSITIVE + '"\n')
        git("add", ".env", "secret.txt", "local.toml")

    with repo(o, api.env, setup) as (s, git, _):
        start = git("rev-parse", "HEAD")
        count = len(api.calls)
        s.trigger("git.refresh")
        s.post("wait", "git", 12000)
        assert draft(s)["request"] == 0 and len(api.calls) == count
        message = (
            "Add the duality proof\n\nUse compact data for the initial conditions."
        )
        enter(s, api, message)
        request = sent(api)
        assert request["scope"] == "staged"
        files = {f["path"]: f for f in request["files"]}
        assert set(files) == {PROOF, CHAPTER, "local.toml"}
        assert request["omitted"] == 2 and request["abbreviated"]
        assert files[PROOF] == {"path": PROOF, "status": "A", "patch": "+=== Duality\n"}
        assert (
            files[CHAPTER]["status"] == "M"
            and "+Choose compact data." in files[CHAPTER]["patch"]
        )
        assert not files["local.toml"]["patch"]
        raw = json.dumps(request)
        assert all(
            x not in raw
            for x in (
                SENSITIVE,
                "notes.md",
                "secret.txt",
                ".env",
                "/Users/",
                "/private/",
                "origin",
                "@",
            )
        )
        assert api.calls[-1][1]["store"] is False
        assert draft(s)["proposal_bytes"] == len(message)
        ime = s.post("ime")
        assert ime["enabled"] and not ime["composing"]
        s.key("cmd+enter")
        assert draft(s)["phase"] == "review" and git("rev-parse", "HEAD") == start
        s.trigger("git.refresh")
        s.post("wait", "git", 12000)
        assert draft(s)["phase"] == "review" and len(api.calls) == count + 1
        snap(s, "git-draft", o)
        s.key("tab")
        assert draft(s)["phase"] == "idle" and draft(s)["bytes"] == len(message)
        assert s.controls()["git.submit"]["hint"] == "Commit staged · 5"
        s.key("cmd+z")
        assert draft(s)["bytes"] == 0 and "git.submit" not in s.controls()
        s.key("cmd+shift+z")
        assert draft(s)["bytes"] == len(message)
        s.post("text", " ✓")
        assert git("rev-parse", "HEAD") == start
        s.key("cmd+enter")
        repo_state = s.post("wait", "git", 12000)["git"]
        assert (
            not repo_state["staged"]
            and PROOF in repo_state["working"]
            and CHAPTER in repo_state["working"]
        )
        assert git("log", "-1", "--format=%B").decode().strip() == message + " ✓"
        assert SENSITIVE.encode() not in git("show", "HEAD:" + PROOF)
        assert draft(s)["bytes"] == 0 and s.source() == MAIN
        print(
            "PASS real index only, scoped context, privacy filters, stable refresh, Tab, undo, edit and explicit commit",
            flush=True,
        )


def unstaged(o, api):
    def setup(git, root):
        git("restore", "--staged", PROOF)
        (root / "notes.md").write_text(SENSITIVE)

    with repo(o, api.env, setup) as (s, git, _):
        previous = git("rev-parse", "HEAD")
        enter(s, api, "ignored", status=429)
        assert "git.ai.use" not in s.controls()
        snap(s, "git-failure", o)
        request = sent(api)
        assert request["scope"] == "all (names only)"
        assert {f["path"]: f["status"] for f in request["files"]} == {
            CHAPTER: "M",
            PROOF: "?",
            "notes.md": "?",
        }
        assert all(not f["patch"] for f in request["files"])
        msg = "Extend the notes\n\n" + "\n".join(
            "Consider case " + str(i) + "." for i in range(1, 10)
        )
        enter(s, api, msg, retry=True)

        def scrub(start, end):
            box = s.controls()["git.message"]
            (track,) = (
                b
                for b in tracks(s)
                if b["x"] < box["x"] + box["width"] / 2 + 6
                and abs(b["y"] - box["y"]) < 2
            )
            drag(s, track, start, end)
            return draft(s)["rows"]

        scrolled = scrub(0.02, 0.99)
        assert scrolled["first"] > 0 and scrolled["first"] + scrolled["visible"] == 11
        snap(s, "git-scrolled", o)
        assert scrub(0.98, 0.01)["first"] == 0
        s.post("resize", 700, 430)
        box = s.controls()["git.message"]
        assert s.controls()["git.ai.use"]["y"] + 10.5 <= s.controls()["shelf.2"]["y"]
        snap(s, "git-compact", o)
        s.post("wheel", 0, 240, box["x"], box["y"])
        snap(s, "git-compact-scroll", o)
        assert draft(s)["rows"] == {"first": 10, "total": 11, "visible": 1}
        click(s, "git.ai.use")
        assert draft(s)["bytes"] == len(msg) and "git.submit" in s.controls()
        s.post("resize", 1220, 799)
        assert scrub(0.98, 0.01)["first"] == 0 and scrub(0.02, 0.99)["first"] == 7
        assert s.controls()["git.submit"]["hint"] == "Stage & commit all · 3"
        s.key("escape")
        assert s.post("state")["pane"] == "source"
        click(s, "git.message")
        assert draft(s)["bytes"] == len(msg) and draft(s)["phase"] == "idle"
        assert git("rev-parse", "HEAD") == previous and not git(
            "diff", "--cached", "--name-only"
        )
        print(
            "PASS no working-tree text, HTTP retry, compact scrolling, click to use, draft retained, no implicit staging",
            flush=True,
        )


def cancel(o, api):
    with repo(o, api.env) as (s, git, _):
        count = len(api.calls)
        previous = git("rev-parse", "HEAD")
        s.trigger("git.commit")
        s.post("preedit", "日本", 3)
        assert draft(s)["phase"] == "idle" and s.post("ime")["composing"]
        s.key("escape")
        s.key("escape")
        time.sleep(0.45)
        assert len(api.calls) == count
        pending = enter(s, api, "Late model", delay=True, pointer=True)
        snap(s, "git-drafting", o)
        s.post("text", "My message")
        assert draft(s)["bytes"] == 10 and draft(s)["phase"] == "idle"
        pending.set()
        s.key("cmd+a")
        s.key("backspace")
        assert draft(s)["bytes"] == 0
        s.key("escape")
        pending = enter(s, api, "Discard this", delay=True)
        click(s, "git.ai.stop")
        assert draft(s)["phase"] == "idle"
        s.key("escape")
        enter(s, api, "Keep this instead")
        pending.set()
        s.post("preedit", "文", 3)
        assert draft(s)["phase"] == "idle" and s.post("ime")["composing"]
        s.post("commit", "文")
        assert draft(s)["bytes"] == 3 and "git.ai.use" not in s.controls()
        s.key("cmd+a")
        s.key("backspace")
        s.key("escape")
        pending = enter(s, api, "Abandoned", delay=True, pointer=True)
        s.button("shelf.1")
        pending.set()
        assert draft(s)["phase"] == "idle" and "git.message" not in s.controls()
        assert git("rev-parse", "HEAD") == previous
        print(
            "PASS preedit before and after generation, typing wins, Stop, delayed replies, focus departure",
            flush=True,
        )


def changed(o, api):
    with repo(o, api.env) as (s, git, root):
        previous = git("rev-parse", "HEAD")
        pending = enter(s, api, "Just the proof", delay=True)
        git("add", "notes.md")
        pending.set()
        wait_for("invalidate old index", lambda: draft(s)["phase"] in ("error", "idle"))
        assert "git.ai.use" not in s.controls()
        s.trigger("git.refresh")
        s.post("wait", "git", 12000)
        assert draft(s)["phase"] == "idle"
        s.post("focus", "source")
        enter(s, api, "New summary")
        assert {f["path"] for f in sent(api)["files"]} == {PROOF, "notes.md"}
        b = s.controls()["git.ai.use"]
        s.post("window", "down", "editor", b["x"], b["y"])
        (root / PROOF).write_text("=== A stronger result\n")
        git("add", PROOF)
        s.trigger("git.refresh")
        s.post("wait", "git", 12000)
        s.post("window", "up", "editor", b["x"], b["y"])
        assert draft(s)["phase"] == "idle" and draft(s)["bytes"] == 0
        assert git("rev-parse", "HEAD") == previous
        print(
            "PASS external Git change during generation and same-file restage between press and release",
            flush=True,
        )


def disabled(o, api):
    count = len(api.calls)
    with repo(o, api.env, ai_commit_suggestions=False) as (s, _, _):
        s.trigger("git.commit")
        assert draft(s)["request"] == 0
        s.post("text", "Manual")
        assert "git.submit" in s.controls()

    def setup(git, root):
        git("restore", "--staged", PROOF)
        (root / ".env").write_text(SENSITIVE)
        git("add", ".env")

    with repo(o, api.env, setup) as (s, _, _):
        s.trigger("git.commit")
        phase(s, "error")
        assert "No eligible" in s.controls()["git.ai.info"]["hint"]
        assert len(api.calls) == count
        print(
            "PASS disabled preference and private-only staged changes never contact the model",
            flush=True,
        )


def exercise(o):
    with provider(o.binary) as api:
        for case in (staged, unstaged, cancel, changed, disabled):
            case(o, api)


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
