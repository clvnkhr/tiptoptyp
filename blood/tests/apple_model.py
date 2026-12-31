"""Apple availability and local edits in the hidden app, with a test-only Swift model."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from ai_commit import repo, draft, phase as git_phase
from ai_edits import SOURCE, OLD, NEW, phase, prompt, snap, source_range, visible as ask_visible
from ai_fixture import provider
from ai_settings import PROFILE, options, visible
from document import configure, wait_for, workspace
from settings_search import prefs

APPLE = "Apple Intelligence"
READY = {"TTT_APPLE_FIXTURE_STATUS": "ready"}
MESSAGE = "Clarify the proof of the heat equation"


def settings(s):
    s.key("cmd+,")
    s.button("AI assistant")
    assert s.post("settings")["group"] == "AI assistant"


def back(s):
    s.key("cmd+w")
    wait_for("editor", lambda: s.focused(s.path.name))


def no_accounts(s):
    for name in ("Connection", "Available models", "Save or replace API key", "Forget API key"):
        assert not visible(s, name)


def reactivate(s, path, status):
    s.post("window", "deactivate")
    path.write_text(status)
    s.post("window", "activate")


def availability_changes(s, path, before):
    reactivate(s, path, "disabled")
    s.key("cmd+i")
    instruction = "Make this more direct."
    s.post("text", instruction)
    assert s.controls()["ask.send"]["hint"] == "Set up AI"
    for _ in range(2):
        reactivate(s, path, "ready")
        assert s.controls()["ask.send"]["hint"].startswith("Send")
        assert prompt(s)["bytes"] == len(instruction)
        s.key("enter")
        phase(s, "review")
        reactivate(s, path, "ready")
        assert prompt(s)["phase"] == "review"
        reactivate(s, path, "disabled")
        phase(s, "prompt")
        assert prompt(s)["bytes"] == len(instruction) and "ask.apply" not in s.controls()
        assert s.controls()["ask.send"]["hint"] == "Set up AI"
    s.key("escape")
    reactivate(s, path, "ready")
    assert s.source() == SOURCE and s.selection() == before and "ai_provider" not in prefs(s)
    print("PASS model loss and recovery on activation, stale proposals dropped and prompt retained")


def installation(o, api):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "model"
        path.write_text("preparing")
        env = {**api.env, "TTT_APPLE_FIXTURE_PATH": str(path)}
        with workspace("Model.typ", SOURCE, o, profile=PROFILE, env=env) as s:
            s.renderer("Tinymist" if o.interactive else "PDFium")
            initial = prefs(s)
            settings(s)
            no_accounts(s)
            assert visible(s, "On-device model")
            snap(s, "apple-preparing", o)
            for status in ("disabled", "ineligible", "older", "unavailable", "ready"):
                path.write_text(status)
                s.button("On-device model")
                assert visible(s, "On-device model") == (status != "ready")
                no_accounts(s)
                snap(s, "apple-" + status, o)
            assert prefs(s) == initial and "ai_provider" not in initial
            s.button("AI provider")
            assert s.menu_open("AI provider") and "menu.item.Apple Intelligence" in s.controls()
            snap(s, "apple-provider", o)
            s.key("escape")
            back(s)
            before = source_range(s)
            s.key("cmd+i")
            s.post("text", "Make this more direct.")
            ask_visible(s)
            snap(s, "apple-selection", o)
            s.key("enter")
            phase(s, "review")
            assert s.source() == SOURCE and s.selection() == before
            assert prompt(s)["bytes"] == len(NEW)
            snap(s, "apple-review", o)
            s.button("ask.apply")
            assert s.source() == SOURCE.replace(OLD, NEW) and s.path.read_text() == SOURCE
            s.key("cmd+z")
            assert s.source() == SOURCE and s.selection() == before
            assert "ai_provider" not in prefs(s)
            print("PASS readiness, recheck, automatic routing, private edit, review, undo and no preference writes")

            availability_changes(s, path, before)
            # Off may already be the displayed fallback during installation.
            # Choosing it explicitly must still prevent activation afterwards.
            reactivate(s, path, "ineligible")
            settings(s)
            assert visible(s, "On-device model")
            options(s, "AI provider", "Off")
            assert prefs(s)["ai_provider"] == "Off"
            assert not visible(s, "On-device model")
            back(s)
            reactivate(s, path, "ready")
            s.key("cmd+i")
            s.post("text", "Write an example.")
            assert s.controls()["ask.send"]["hint"] == "Set up AI"
            s.key("enter")
            wait_for("explicit Off", lambda: s.focused("Settings"))
            options(s, "AI provider", "OpenAI")
            wait_for("saved cloud choice", lambda: visible(s, "OpenAI model ID"))
            assert prefs(s)["ai_provider"] == "OpenAI"
            back(s)
            settings(s)
            assert visible(s, "OpenAI model ID")
            options(s, "AI provider", APPLE)
            assert prefs(s)["ai_provider"] == APPLE
            no_accounts(s)
            back(s)
            phase(s, "prompt")
            assert prompt(s)["bytes"] == len("Write an example.")
            s.key("enter")
            phase(s, "review")
            s.button("ask.back")
            s.key("escape")
            assert s.source() == SOURCE and not api.calls
            print("PASS explicit Off and configured providers win, return to local preserves prompt, no HTTP")


def interruption(o, api):
    env = {**api.env, **READY, "TTT_APPLE_FIXTURE_WAIT": "650"}
    with workspace("Paused.typ", SOURCE, o, profile=PROFILE, env=env) as s:
        before = source_range(s)
        s.key("cmd+i")
        s.post("text", "Shorten.")
        s.key("enter")
        phase(s, "waiting")
        s.button("ask.stop")
        phase(s, "prompt")
        s.key("enter")
        phase(s, "waiting")
        s.button("ask.provider")
        wait_for("change during generation", lambda: s.focused("Settings"))
        options(s, "AI provider", "Off")
        back(s)
        phase(s, "prompt")
        assert s.controls()["ask.send"]["hint"] == "Set up AI"
        settings(s)
        options(s, "AI provider", APPLE)
        back(s)
        s.key("enter")
        phase(s, "review")
        assert s.selection() == before and s.source() == SOURCE
        s.button("ask.back")
        s.key("escape")
        assert not api.calls
        print("PASS Stop, provider switch during local generation, stale response rejected and retry")

    env = {**api.env, **READY, "TTT_APPLE_FIXTURE_ERROR": "context"}
    with workspace("Limit.typ", SOURCE, o, profile=PROFILE, env=env) as s:
        source_range(s)
        s.key("cmd+i")
        s.post("text", "Keep the complete selection.")
        s.key("enter")
        phase(s, "error")
        assert "smaller selection" in prompt(s)["issue"]
        assert prompt(s)["bytes"] == len("Keep the complete selection.")
        assert "ask.apply" not in s.controls() and s.source() == SOURCE and not api.calls
        snap(s, "apple-limit", o)
        s.key("escape")
        print("PASS no silent truncation or provider change when an edit exceeds local context")


def messages(o, api):
    with repo(o, {**api.env, **READY, "TTT_APPLE_FIXTURE_LIMIT": "yes"}, ai_provider=None) as (s, git, _):
        head = git("rev-parse", "HEAD")
        index = git("write-tree")
        s.trigger("git.commit")
        git_phase(s, "review")
        assert draft(s)["proposal_bytes"] == len(MESSAGE) and not draft(s)["bytes"]
        snap(s, "apple-git", o)
        s.key("tab")
        assert draft(s)["bytes"] == len(MESSAGE)
        s.key("cmd+z")
        assert not draft(s)["bytes"] and git("rev-parse", "HEAD") == head
        assert git("write-tree") == index and not api.calls
    with repo(o, {**api.env, "TTT_APPLE_FIXTURE_STATUS": "disabled"}, ai_provider=APPLE) as (s, _, _):
        s.trigger("git.commit")
        assert draft(s)["request"] == 0 and draft(s)["phase"] == "idle"
        s.post("text", "My message")
        assert draft(s)["bytes"] == 10 and "git.submit" in s.controls()
    print("PASS automatic local draft, bounded names retry, Tab, undo, unchanged Git index and manual fallback")


def unsupported_jobs(o, api):
    for operation in ("Models", "ForgetKey", {"SaveKey": {"0": "unused"}}, {"Generate": {"0": {
            "task": "Rewrite", "input": "synthetic"}}}):
        address = "http://127.0.0.1:1/v1" if "Generate" in operation else ""
        job = dict(profile=dict(provider="Apple", address=address, model=""), operation=operation)
        p = subprocess.run([o.binary, "--assistant-worker"], text=True, input=json.dumps(job),
                           env={**os.environ, **api.env, **READY}, capture_output=True, timeout=8, check=True)
        assert "Failed" in json.loads(p.stdout) and "unused" not in p.stdout and not api.calls
    print("PASS Apple rejects account operations and custom endpoints")


def on_device(o):
    """Explicit real generation with fixed sample data, independent of the user's preferences."""
    assert b"TTT_APPLE_FIXTURE_STATUS" not in o.binary.read_bytes()
    state = subprocess.check_output([o.binary, "--check-apple-model"], text=True, timeout=10).strip()
    print("SystemLanguageModel", state, flush=True)
    if state != "ready":
        raise SystemExit(77)
    edit = {
        "instruction": "Correct only the spelling mistake.",
        "target": "replace", "language": "Typst",
        "selection": "The proof is complte.",
    }
    changes = {
        "scope": "staged",
        "files": [{"path": "heat.typ", "status": "M",
                   "patch": "-We study heat flow.\n+We study heat flow with a fixed boundary temperature.\n"}],
    }
    for kind, operation in [
        ("Edit", {"Edit": {"0": {"root": "", "source": edit}}}),
        ("Git", {"Generate": {"0": {"task": "Commit", "input": json.dumps(changes)}}}),
    ]:
        job = dict(profile=dict(provider="Apple", address="", model=""), operation=operation)
        result = subprocess.run([o.binary, "--assistant-worker"], text=True, capture_output=True,
                                input=json.dumps(job), timeout=148, check=True)
        response = json.loads(result.stdout)
        assert "Suggestion" in response, response
        value = response["Suggestion"]["0"]
        assert value.strip() and not value.strip().startswith("```") and "\x00" not in value, value
        if kind == "Edit":
            assert "complete" in value.lower() and "complte" not in value.lower(), value
        else:
            assert len(value) <= 4096
        print("PASS on-device", kind, repr(value), flush=True)


def exercise(o):
    if o.on_device:
        return on_device(o)
    assert b"TTT_APPLE_FIXTURE_STATUS" in o.binary.read_bytes()
    with provider(o.binary) as api:
        unsupported_jobs(o, api)
        installation(o, api)
        interruption(o, api)
        messages(o, api)
        assert not api.calls


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--on-device", action="store_true", help="Use Apple's on-device model with synthetic text")
    exercise(configure(parser))
