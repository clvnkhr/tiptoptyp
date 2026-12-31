"""Inline AI editing through the hidden Blood renderer and loopback request recorder."""

import argparse
import json

from ai_fixture import provider
from ai_settings import PROFILE, options
from document import configure, workspace, wait_for
from settings_search import prefs

SOURCE = (
    "= The curve\n\nNear the lake 🦆 we measured a path.\n\n"
    "We make use of $r$ to indicate the radius.\n\n"
    "== Bounds\n\nThe path stays in a circle.\n"
)
OLD = "We make use of $r$ to indicate the radius."
NEW = "We write $r$ for the radius."
PROVIDER = {**PROFILE, "ai_provider": "OpenAI", "floating_status_history": False}


def units(text):
    return len(text.encode("utf-16-le")) // 2


def prompt(s):
    return s.post("assistant")["assistant"]


def phase(s, name):
    wait_for(name, lambda: prompt(s)["phase"] == name)


def snap(s, name, o):
    if o.capture:
        s.snapshot(name)


def visible(s):
    a = prompt(s)
    assert a["phase"] != "closed"
    x, y, width, height = a["bounds"]
    win = s.post("state")["window"]
    w, h = win["size"]
    assert x >= 6 and x + width <= w - 6 and y >= 35 and y + height <= h - 6, (a, win)
    box = s.controls()["ask.field"]
    ime = s.post("ime")
    assert ime["enabled"] and win["responder"] == "ask.field", (ime, win)
    assert (
        abs(ime["x"] - box["x"]) <= box["width"] / 2
        and abs(ime["y"] - box["y"]) < box["height"] / 2
    )
    assert len(s.post("windows")["windows"]) == 1


def sent(api):
    path, body = api.calls[-1]
    raw = (
        body["input"]
        if path.endswith("/responses")
        else body["messages"][-1]["content"]
    )
    return json.loads(raw)


def source_range(s):
    start = units(SOURCE.split(OLD)[0])
    s.select(start, units(OLD))
    assert s.selection() == [start, units(OLD)]
    return s.selection()


def issue(s, api, output, **kwargs):
    gate = api.queue(output, **kwargs)
    seq = len(api.calls)
    s.key("enter")
    wait_for("assistant HTTP request", lambda: len(api.calls) > seq)
    if kwargs.get("delay"):
        phase(s, "waiting")
    else:
        wait_for(
            "assistant review or issue",
            lambda: prompt(s)["phase"] in ("review", "error"),
        )
    return gate


def selection(o, api):
    style = "blood-light" if o.interactive else "blood-dark"
    with workspace(
        "Curve.typ",
        SOURCE,
        o,
        profile=PROVIDER,
        env=api.env,
        extra=("--ui-theme", style),
    ) as s:
        s.renderer("Tinymist" if o.interactive else "PDFium")
        before = source_range(s)
        s.post("window", "key", "editor", "cmd+i")
        phase(s, "prompt")
        visible(s)
        assert prompt(s)["scope"] == "Selection"
        s.post("preedit", "要約", 3)
        assert s.post("ime")["composing"]
        s.post("commit", "要約")
        assert prompt(s)["bytes"] == 6 and s.source() == SOURCE
        s.key("cmd+a")
        s.post("text", "Make this more direct.")
        s.key("shift+enter")
        s.post("text", "Preserve the formula.")
        expected = "Make this more direct.\nPreserve the formula."
        assert prompt(s)["bytes"] == len(expected)
        assert expected not in json.dumps(prompt(s))
        s.key("tab")
        assert s.menu_open("Source context")
        snap(s, "inline-context", o)
        s.key("escape")
        assert s.source() == SOURCE
        gate = issue(s, api, NEW, delay=True)
        assert sent(api) == dict(
            instruction=expected,
            language="Typst",
            target="replace",
            before="",
            after="",
            selection=OLD,
            files=[],
        )
        s.key("enter")
        assert prompt(s)["phase"] == "waiting"
        snap(s, "inline-wait", o)
        assert s.source() == SOURCE and s.selection() == before
        gate.set()
        phase(s, "review")
        visible(s)
        s.button("ask.back")
        phase(s, "prompt")
        assert s.source() == SOURCE
        s.key("cmd+a")
        s.key("cmd+c")
        assert s.post("clipboard")["clipboard"] == expected
        issue(s, api, NEW)
        phase(s, "review")
        snap(s, "inline-review", o)
        s.key("cmd+right")
        s.post("text", " Carefully.")
        s.key("cmd+z")
        assert s.source() == SOURCE and prompt(s)["bytes"] == len(NEW)
        s.key("cmd+shift+z")
        s.key("cmd+enter")
        phase(s, "closed")
        accepted = SOURCE.replace(OLD, NEW + " Carefully.")
        assert s.source() == accepted and s.path.read_text() == SOURCE
        s.key("cmd+z")
        assert s.source() == SOURCE and s.selection() == before
        s.key("cmd+shift+z")
        assert s.source() == accepted
        s.key("cmd+z")
        assert s.source() == SOURCE
        print(
            "PASS hidden host ⌘I, IME, multiline prompt, exact selection-only payload, editable review, prompt recovery and one-step undo/redo"
        )


def extras(o, api):
    files = {
        "drafts/wind.typ": "= Original\n",
        "sources/book.bib": "@book{lake, title={The Lake}}\n",
        "drafts/secret.txt": "ignored",
        ".env": "ignored",
        "a.png": b"\x89PNG",
        ".hidden/title.typ": "private",
    }
    profile = {
        **PROVIDER,
        "ai_provider": "LM Studio",
        "ai_studio_model": "a-local-model",
    }
    with workspace(
        "Files.typ",
        SOURCE,
        o,
        profile=profile,
        env=api.env,
        files=files,
        symlinks={"out.typ": "drafts/wind.typ", "alias": "sources"},
    ) as s:
        s.renderer("Tinymist" if o.interactive else "PDFium")
        root = s.path.parent
        path = root / "drafts/wind.typ"
        s.post("open", str(path))
        scratch = "= Unsaved wind\n"
        s.replace(scratch)
        s.post("open", str(s.path))
        wait_for("owner", lambda: s.source() == SOURCE)
        source_range(s)
        s.trigger("edit.assistant")
        phase(s, "prompt")
        s.button("ask.scope")
        s.button("menu.item.Document")
        s.button("ask.files")
        wait_for("catalog", lambda: s.menu_open("Workspace files"))
        names = {
            x["hint"]
            for x in s.post("controls")["controls"]
            if x["name"].startswith("menu.item.")
        }
        assert names == {"drafts/wind.typ", "sources/book.bib"}, names
        s.button("drafts/wind.typ")
        assert prompt(s)["attachments"] == 1
        s.button("ask.remove")
        assert prompt(s)["attachments"] == 0
        for filename in sorted(names):
            s.button("ask.files")
            s.button(filename)
        s.post("text", "Mention the direction of the wind.")
        snap(s, "inline-files", o)
        issue(s, api, "I use $r$ for the radius.")
        data = sent(api)
        assert data["before"] + data["selection"] + data["after"] == SOURCE
        assert data["files"] == [
            {"path": name, "text": scratch if name.endswith(".typ") else files[name]}
            for name in sorted(names)
        ]
        assert str(root) not in str(data) and "ignored" not in str(data)
        assert api.calls[-1][0] == "/127.0.0.1/v1/chat/completions"
        s.key("escape")
        assert prompt(s)["phase"] == "prompt"
        count = len(api.calls)
        # Replacing an entire directory after picking a file must never follow the new link.
        (root / "sources").rename(root / "moved")
        (root / "sources").symlink_to("moved")
        s.key("enter")
        phase(s, "error")
        assert len(api.calls) == count and "attachment" in prompt(s)["issue"]
        snap(s, "inline-attachment-error", o)
        s.key("escape")
        assert s.source() == SOURCE
        s.post("open", str(path))
        assert s.source() == scratch
        s.key("cmd+z")
        assert s.source() == files["drafts/wind.typ"]
        print(
            "PASS whole-file gap, manual multi-file context, unsaved buffer, relative paths, link replacement refused before HTTP"
        )


def settings(o, api):
    start = len(api.calls)
    with workspace("Optional.typ", SOURCE, o, profile={**PROFILE, "ai_provider": "Off"}, env=api.env) as s:
        s.renderer("Tinymist" if o.interactive else "PDFium")
        s.select(0)
        s.key("cmd+i")
        visible(s)
        s.post("text", "Write a title.")
        snap(s, "inline-off", o)
        s.button("ask.send")
        wait_for("AI Settings", lambda: s.focused("Settings"))
        assert s.post("settings")["group"] == "AI assistant"
        options(s, "AI provider", "OpenCode")
        wait_for("save provider", lambda: prefs(s).get("ai_provider") == "OpenCode")
        s.key("cmd+w")
        wait_for("owner", lambda: s.focused(s.path.name))
        assert prompt(s)["bytes"] == len("Write a title.") and len(api.calls) == start
        s.button("ask.scope")
        s.button("menu.item.Prompt")
        issue(s, api, "= The lake\n\n")
        phase(s, "review")
        assert api.calls[-1][0] == "/opencode.ai/inference/openai/v1/responses"
        data = sent(api)
        assert data["target"] == "insert" and not any(
            data[x] for x in ("before", "after", "selection", "files")
        )
        s.button("ask.apply")
        assert s.source() == "= The lake\n\n" + SOURCE
        s.key("cmd+z")
        assert s.source() == SOURCE
        print(
            "PASS explicit Off, setup returns to prompt, no-source OpenCode request and explicit pointer acceptance"
        )


def stale(o, api):
    with workspace(
        "Owner.typ",
        SOURCE,
        o,
        profile=PROVIDER,
        env=api.env,
        files={"other.typ": "= Other\n"},
    ) as s:
        s.renderer("Tinymist" if o.interactive else "PDFium")
        s.key("cmd+backslash")
        s.select(units(SOURCE))
        s.key("cmd+i")
        s.post("text", "Add a sentence.")
        assert prompt(s)["scope"] == "Nearby"
        gate = issue(s, api, "stale", delay=True)
        assert sent(api)["before"] == SOURCE and not sent(api)["after"]
        s.post("text", " Keep it short.")
        phase(s, "prompt")
        gate.set()
        issue(s, api, "secret status", status=429)
        phase(s, "error")
        assert "quota" in prompt(s)["issue"] and "secret" not in prompt(s)["issue"]
        gate = issue(s, api, "again", delay=True)
        s.button("ask.stop")
        gate.set()
        phase(s, "prompt")
        gate = issue(s, api, "late", delay=True)
        s.key("f7")
        phase(s, "closed")
        gate.set()
        assert s.source() == SOURCE
        s.key("cmd+i")
        s.post("text", "New request.")
        issue(s, api, "current")
        phase(s, "review")
        assert prompt(s)["bytes"] == 7
        s.post("resize", 680, 415)
        visible(s)
        snap(s, "inline-split", o)
        s.post("open", str(s.path.parent / "other.typ"))
        phase(s, "closed")
        assert "ask.apply" not in s.controls()
        s.post("open", str(s.path))
        assert s.source() == SOURCE
        s.key("cmd+i")
        s.post("text", "Abort on click.")
        gate = issue(s, api, "bad", delay=True)
        pane = s.controls()["source"]
        s.post("click", pane["x"], pane["y"] + pane["height"] * 0.43)
        gate.set()
        phase(s, "closed")
        assert s.source() == SOURCE
        print(
            "PASS edit to cancel, HTTP error and retry, Stop, switch split views, late results, document departure, outside click"
        )


def tex(o, api):
    source = "\\documentclass{article}\n\\begin{document}\n\\section{A curve}\nMeasure $r$.\n\\end{document}\n"
    request = "Propose a short example."
    profile = {
        **PROVIDER,
        "ai_provider": "OpenAI-compatible",
        "ai_compatible_model": "local/test",
    }
    with workspace("Math.tex", source, o, profile=profile, env=api.env) as s:
        s.renderer("PDFium")
        s.select(source.index("$r$"), 3)
        s.key("cmd+shift+p")
        s.post("text", "Ask AI at cursor")
        assert s.post("menu")["menu"]["selected"] == "edit.assistant"
        s.key("enter")
        phase(s, "prompt")
        s.post("text", request)
        pending = issue(s, api, "late", delay=True)
        assert sent(api)["language"] == "LaTeX" and sent(api)["selection"] == "$r$"
        assert api.calls[-1][0] == "/127.0.0.1/v1/chat/completions"
        s.button("ask.provider")
        wait_for("provider settings", lambda: s.focused("Settings"))
        options(s, "AI provider", "OpenCode")
        wait_for("other provider", lambda: prefs(s).get("ai_provider") == "OpenCode")
        s.key("cmd+w")
        pending.set()
        phase(s, "prompt")
        assert prompt(s)["bytes"] == len(request)
        replacement = "\n".join("A line of text." for _ in range(24))
        issue(s, api, replacement)
        phase(s, "review")
        snap(s, "inline-tex", o)
        p = s.controls()["ask.field"]
        s.post("wheel", 0, 165, p["x"], p["y"])
        snap(s, "inline-tex-scroll", o)
        s.key("cmd+down")
        s.post("text", " End.")
        s.button("ask.apply")
        assert s.source() == source.replace("$r$", replacement + " End.")
        s.key("cmd+z")
        assert s.source() == source
        print(
            "PASS TeX palette and compatible route, inflight provider change, long proposal review and one-step undo"
        )


def exercise(o):
    with provider(o.binary) as api:
        for case in (selection, extras, settings, stale, tex):
            case(o, api)


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
