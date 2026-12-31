"""The shipping binary keeps drive isolated, even with a configured model."""

import argparse
import os
import subprocess

from ai_commit import draft, repo
from ai_settings import PROFILE
from document import configure, workspace


def exercise(o):
    binary = o.binary.read_bytes()
    assert b"TTT_AI_FIXTURE_PORT" not in binary and b"TTT_APPLE_FIXTURE_" not in binary
    status = subprocess.check_output([o.binary, "--check-apple-model"], timeout=10, text=True,
                                     env={**os.environ, "TTT_APPLE_FIXTURE_STATUS": "invalid"}).strip()
    assert status in {"older", "unsupported", "disabled", "ineligible", "preparing", "unavailable", "ready"}
    print("Apple system model", status, flush=True)
    text = "= Research\n\nThe result holds.\n"
    profile = {
        **PROFILE,
        "ai_provider": "LM Studio",
        "ai_studio_model": "test",
        "ai_studio_endpoint": "http://127.0.0.1:1/v1",
    }
    with workspace("Offline.typ", text, o, profile=profile) as s:
        s.renderer("Tinymist" if o.interactive else "PDFium")
        s.select(2, 8)
        s.key("cmd+i")
        s.post("text", "Summarize this.")
        s.key("enter")
        state = s.post("assistant")["assistant"]
        assert state["phase"] == "error" and "isolated" in state["issue"]
        assert "ask.apply" not in s.controls() and "ask.field" in s.controls()
        if o.capture:
            s.snapshot("offline-assistant")
        s.key("escape")
        assert s.selection() == [2, 8] and s.source() == text
        s.key("cmd+i")
        s.post("text", "a" * 16385)
        s.key("enter")
        assert "16 KiB" in s.post("assistant")["assistant"]["issue"]
        s.key("cmd+i")
        assert s.post("assistant")["assistant"]["phase"] == "closed"
        print(
            "PASS normal drive blocks AI before launch and preserves selection, field and prompt limit"
        )

    with workspace("Local.typ", text, o, profile=PROFILE) as s:
        s.renderer("Tinymist" if o.interactive else "PDFium")
        s.key("cmd+i")
        s.post("text", "Add a heading.")
        if s.controls()["ask.send"]["hint"] == "Set up AI":
            s.key("enter")
            assert s.post("settings")["group"] == "AI assistant"
            if o.capture:
                s.snapshot("apple-availability")
            s.key("cmd+w")
        else:
            s.key("enter")
            assert "isolated" in s.post("assistant")["assistant"]["issue"]
        s.key("escape")
        assert s.source() == text
        print("PASS shipping default stays isolated without inference or cloud fallback")

    with repo(o, {}, **profile) as (s, git, _):
        before = git("rev-parse", "HEAD")
        s.trigger("git.commit")
        assert draft(s)["phase"] == "error"
        assert "isolated" in s.controls()["git.ai.info"]["hint"]
        assert "git.ai.use" not in s.controls()
        s.post("text", "Manual")
        assert draft(s)["phase"] == "idle" and "git.submit" in s.controls()
        assert git("rev-parse", "HEAD") == before
        print(
            "PASS isolated Git assistant never launches and manual drafting remains available"
        )


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
