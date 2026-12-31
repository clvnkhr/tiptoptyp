"""Isolated provider setup, delayed catalog changes and editable model IDs."""

import argparse
import threading

from ai_fixture import SENSITIVE, provider
from document import configure, workspace, wait_for
from settings_search import prefs

TEXT = "= Connections\n\n" + SENSITIVE + "\n"
PROFILE = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}


def options(s, label, option):
    s.button(label)
    assert s.menu_open(label)
    s.button("menu.item." + option)
    assert not s.menu_open(label)


def visible(s, name):
    return any(
        x["name"] == "settings.item" and x["hint"] == name
        for x in s.post("controls")["controls"]
    )


def exercise(o):
    theme = "blood-light" if o.interactive else "blood-dark"
    with (
        provider(o.binary) as api,
        workspace(
            "Connections.typ",
            TEXT,
            o,
            env=api.env,
            profile={**PROFILE, "ai_provider": "Off"},
            extra=("--ui-theme", theme),
        ) as s,
    ):
        s.renderer("Tinymist" if o.interactive else "PDFium")
        s.select(TEXT.index(SENSITIVE), len(SENSITIVE))
        s.key("cmd+c")
        assert s.post("clipboard")["clipboard"] == SENSITIVE
        before = s.selection()
        s.key("cmd+,")
        s.button("AI assistant")
        assert s.post("settings")["group"] == "AI assistant"
        assert not visible(s, "Connection") and not api.calls
        if o.capture:
            s.snapshot("provider-off")
        s.button("Suggest Git commit messages")
        wait_for(
            "disable Git suggestion",
            lambda: prefs(s).get("ai_commit_suggestions") is False,
        )
        options(s, "AI provider", "LM Studio")
        wait_for("LM Studio", lambda: visible(s, "LM Studio base URL"))
        assert not api.calls
        s.button("LM Studio base URL")
        s.key("cmd+a")
        s.post("text", "https://example.com/v1")
        s.key("enter")
        assert "local" in s.post("settings")["issue"]
        if o.capture:
            s.snapshot("provider-invalid")
        s.key("cmd+a")
        s.post("text", "http://localhost:4321/v1/")
        s.key("enter")
        wait_for(
            "local base URL", lambda: "4321" in prefs(s).get("ai_studio_endpoint", "")
        )
        api.models = ["local-A", "embedding-B", "local-C"]
        s.button("Connection")
        wait_for("server models", lambda: visible(s, "Available models"))
        assert api.calls == [("/127.0.0.1/v1/models", None)], api.calls
        options(s, "Available models", "local-C")
        wait_for("model choice", lambda: prefs(s).get("ai_studio_model") == "local-C")
        if o.capture:
            s.snapshot("provider-local")
        print(
            "PASS opt-in, inline validation, local-only route, loaded catalog and model choice"
        )
        api.catalog_gate = threading.Event()
        api.gates.append(api.catalog_gate)
        s.button("Connection")
        wait_for("pending load", lambda: len(api.calls) == 2)
        assert visible(s, "Available models")
        options(s, "AI provider", "OpenAI")
        api.catalog_gate.set()
        wait_for("OpenAI", lambda: visible(s, "OpenAI model ID"))
        assert not visible(s, "Available models")
        assert len(api.calls) == 2
        s.button("Save or replace API key")
        wait_for("save key", lambda: visible(s, "Forget API key"))
        assert SENSITIVE not in str(s.post("settings")) and SENSITIVE not in str(
            prefs(s)
        )
        if o.capture:
            s.snapshot("provider-cloud")
        s.button("Forget API key")
        s.button("Forget API key")
        wait_for("forget key", lambda: visible(s, "Save or replace API key"))
        s.button("OpenAI model ID")
        s.key("cmd+a")
        s.post("text", "sk-test-no-secret")
        s.key("enter")
        assert "Keychain" in s.post("settings")["issue"]
        s.key("escape")
        api.models = ["gpt-test"]
        s.button("Connection")
        wait_for("OpenAI list", lambda: visible(s, "Available models"))
        assert api.calls[-1] == ("/api.openai.com/v1/models", None)
        options(s, "Available models", "gpt-test")
        wait_for("OpenAI model", lambda: prefs(s).get("ai_openai_model") == "gpt-test")
        assert prefs(s)["ai_studio_model"] == "local-C"
        options(s, "AI provider", "OpenCode")
        assert not visible(s, "Available models")
        api.catalog_gate = threading.Event()
        api.gates.append(api.catalog_gate)
        s.button("Connection")
        wait_for("OpenCode list", lambda: len(api.calls) == 4)
        assert api.calls[-1] == ("/opencode.ai/inference/v1/models", None)
        s.key("cmd+w")
        api.catalog_gate.set()
        wait_for("settings close", lambda: s.focused(s.path.name))
        assert s.source() == TEXT and s.selection() == before
        assert len(s.post("windows")["windows"]) == 1
        assert not any(
            k in str(prefs(s)) for k in (SENSITIVE, "sk-test", "fixture-only-key")
        )
        print(
            "PASS retained list while loading, provider change, canceled reply, ephemeral Keychain, no secrets persisted"
        )


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
