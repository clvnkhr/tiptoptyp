"""Offline Harper diagnostics through the Blood UI, with real manual math fixtures."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

from document import ROOT, configure, wait_for, workspace

HARPER = {"english_grammar": True, "ltex": {"enabled": False}}


def worker_contract(node="node"):
    # Exercise the full packaged engine in a path that requires URL
    # decoding. The worker should never load either inlined JS payload.
    services = ROOT / "blood/services"
    with tempfile.TemporaryDirectory(prefix="ttt β # 100% ") as folder:
        package = Path(folder) / "Preview App.app/Contents/Resources/blood/services"
        package.mkdir(parents=True)
        worker = package / "harper.mjs"
        shutil.copyfile(services / worker.name, worker)
        shutil.copyfile(services / "messages.mjs", package / "messages.mjs")
        for name in ("harper.js", "fflate"):
            entry = Path("node_modules") / name
            shutil.copytree(services / entry, package / entry,
                            ignore=shutil.ignore_patterns("*Inlined*", "harper_wasm_slim_bg.wasm"))
        text = "🌳 This sentnce repeats the the word.\n"
        params = [{"words": [], "rules": {}, "american": False},
                  {"words": ["sentnce"], "rules": {}, "american": True},
                  {"words": [], "rules": {"NotARealHarperRule": True}, "american": False}]
        frames = bytearray()
        for i, index in enumerate((0, 1, 2, 1, 0, 0), 1):
            request = {"id": i, "params": {"text": text, "markdown": False, "options": params[index]}}
            payload = json.dumps(request, ensure_ascii=False).encode()
            frames.extend(f"Content-Length: {len(payload)}\r\n\r\n".encode() + payload)
        process = subprocess.run([node, worker], cwd=package, input=bytes(frames), capture_output=True,
                                 timeout=45, check=True)
        replies = []
        wire = process.stdout
        while wire:
            header, wire = wire.split(b"\r\n\r\n", 1)
            assert header.startswith(b"Content-Length: ")
            size = int(header.split(b": ")[1])
            reply = json.loads(wire[:size])
            assert reply["id"] == len(replies)+1
            replies.append(reply)
            wire = wire[size:]
        assert len(replies) == 6 and "error" in replies[2]
        a, b = replies[0]["result"], replies[1]["result"]
        assert replies[3]["result"] == b and a == replies[4]["result"] == replies[5]["result"]
        assert len(a) == 2 and len(b) == 1, (a, b)
        typo, = [issue for issue in a if "sentence" in issue["suggestions"]]
        start = len("🌳 This ".encode())
        assert typo["span"] == {"start": start, "end": start+7} and typo not in b
    print("PASS full local Harper, encoded bundle path, framed requests, Unicode spans and failed reload recovery", flush=True)


def findings(s, provider="Harper"):
    state = s.post("wait", "writing", 30000)
    return [(i, row) for i, row in enumerate(state["issues"]) if provider in row["group"]]


def prose(opts):
    for ext, fmt in [("typ", "#emph[the]"), ("tex", r"\emph{the}")]:
        file = "harper-math-prose." + ext
        initial = (ROOT / "manual-tests" / file).read_text()
        with workspace(file, initial, opts, profile=HARPER) as s:
            s.trigger("view.problems")
            clean = findings(s)
            assert not clean, clean
            s.renderer("Tinymist" if opts.interactive and ext == "typ" else "PDFium")
            start = initial.index("We obtain")
            s.select(start)
            insert = f"This sentnce repeats the {fmt} word.\n\n"
            s.post("text", insert)
            written = initial[:start] + insert + initial[start:]
            assert s.source() == written
            issues = findings(s)
            assert len(issues) == 2, issues
            typo, = [i for i, r in issues if "sentnce" in r["label"]]
            s.button(f"problem.{typo}")
            assert s.selection() == [written.index("sentnce"), 7], s.selection()
            if opts.capture:
                s.snapshot("Harper " + ext)
            s.replace(initial)
            assert not findings(s)
            assert s.path.read_text() == initial
        print("PASS math, inline formatting, spelling jump and clean recovery", ext, flush=True)


def change(s, title, value=None):
    document = s.post("state")["window"]["title"]
    s.key("cmd+shift+p")
    wait_for("Commands", lambda: s.menu_open("Commands"))
    s.post("text", title)
    s.key("enter")
    if value is not None:
        field = {"Harper rules": "harper_rule_overrides", "User dictionary": "harper_dictionary"}[title]
        wait_for(title, lambda: s.focused("Settings") and s.post("settings")["focus"] == "settings.value." + field)
        s.key("cmd+a")
        if value:
            s.post("text", value)
        else:
            s.key("backspace")
        s.key("cmd+enter")
        wait_for("inline setting applied", lambda: "settings.accept" not in s.controls())
        s.key("cmd+w")
    wait_for("source after settings", lambda: s.focused(document))


def actions(opts):
    text = "😀 This sentnce contains a apple from the the tree.\n"
    with workspace("words.typ", text, opts, profile=HARPER) as s:
        s.trigger("view.problems")
        rows = findings(s)
        assert len(rows) == 3, rows
        single, = [i for i, row in rows if "indefinite" in row["label"]]
        spell, = [i for i, row in rows if "sentnce" in row["label"]]
        s.post("focus", "source")
        s.select(0)
        for _ in range(2):
            s.key("cmd+semicolon")
            assert s.selection() == [text.index("sentnce") + 1, 7]
        s.button(f"problem.{spell}")
        assert s.selection() == [text.index("sentnce") + 1, 7]
        if opts.capture:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.snapshot("Problem actions")
        s.button(f"writing.fix.{single}")
        assert s.source() == text.replace("a apple", "an apple")
        assert not any(k.startswith("writing.") for k in s.controls())
        assert any(r["group"].endswith("updating") for r in s.post("problems")["issues"])
        s.key("cmd+z")
        assert s.source() == text
        rows = findings(s)
        s.button(f"writing.all.{single}")
        assert s.source() == text.replace("a apple", "an apple").replace("the the", "the"), s.source()
        assert len(findings(s)) == 1
        s.key("cmd+z")
        assert s.source() == text
        rows = findings(s)
        s.button(f"writing.choose.{spell}")
        wait_for("suggestions", lambda: s.menu_open("Choose a correction"))
        s.post("text", "sentence")
        s.key("enter")
        assert s.source() == text.replace("sentnce", "sentence")
        s.key("cmd+z")
        findings(s)
        s.button(f"writing.add.{spell}")
        assert len(findings(s)) == 2
        change(s, "User dictionary", "")
        assert len(findings(s)) == 3
        change(s, "Harper grammar checks")
        assert not findings(s)
        change(s, "Harper grammar checks")
        assert len(findings(s)) == 3
        assert s.source() == s.path.read_text() == text
    print("PASS Unicode, single and batch fixes, alternatives, undo, dictionary and disable/re-enable", flush=True)


def boundaries(opts):
    for ext, comment in [("typ", "//"), ("tex", "%")]:
        sentence = "This sentnce repeats the the word.\n"
        test = sentence + comment + " ttt: off\n" + sentence + comment + " ttt: on\n" + sentence
        with workspace("guards." + ext, test, opts, profile=HARPER) as s:
            assert len(findings(s)) == 4
            s.replace(test.replace("ttt:", "test:"))
            assert len(findings(s)) == 6
            s.replace("Misspelld is a typo. We know Misspelld and misspelld.\n")
            assert len(findings(s)) == 3
            change(s, "Ignore capitalized names")
            rows = findings(s)
            assert len(rows) == 2, rows
            s.replace("This is a good sentence.\n")
            s.key("cmd+n")
            assert not findings(s)
            s.key("cmd+w")
            assert not findings(s)
            s.restore()
    print("PASS controls, name filtering, supersession and tab recovery", flush=True)


def dictionary(opts):
    first = "The sentnce includes a apple.\n"
    second = "A diffrent document.\n"
    with workspace("one.typ", first, opts, files={"two.typ": second}, profile=HARPER) as s:
        prefs = s.path.parent / "prefs/app.ron"

        def words():
            return json.loads(json.loads(prefs.read_text())["tiptoptyp.settings.v1"]).get("harper_dictionary", "")

        def harper_processes():
            return sum(g["processes"] for g in s.post("memory")["groups"] if g["name"] == "Harper")

        assert len(findings(s)) == 2 and harper_processes() == 1
        s.trigger("file.new_window")
        wait_for("new window", lambda: len(s.post("windows")["windows"]) >= 2)
        s.post("open", str(s.path.with_name("two.typ")))
        wait_for("second window", lambda: s.focused("two.typ"))
        assert len(findings(s)) == 1 and harper_processes() == 2
        s.trigger("application.settings")
        wait_for("Settings", lambda: s.focused("Settings"))
        s.button("Grammar & spelling")
        controls = s.controls()
        assert controls["dictionary.word.0"]["hint"] == "diffrent", controls
        assert controls["dictionary.word.1"]["hint"] == "sentnce", controls
        s.key("tab")
        s.key("space")
        s.key("down")
        s.key("space")
        assert not words() and "dictionary.add" in s.controls()
        if opts.capture:
            s.snapshot("Personal dictionary")
        s.key("enter")
        wait_for("shared dictionary", lambda: words() == "diffrent\nsentnce\n")
        s.key("escape")
        assert not findings(s)
        assert s.source() == second == s.path.with_name("two.typ").read_text()
        s.trigger("window.close")
        wait_for("first window", lambda: s.focused("one.typ"))
        issues = findings(s)
        assert harper_processes() == 1
        assert len(issues) == 1 and "indefinite" in issues[0][1]["label"], issues
        assert first == s.source() == s.path.read_text()
    print("PASS cross-window personal dictionary checklist, explicit commit and retained grammar", flush=True)


def rules(opts):
    text = ("We inspect qzorthal today.\nWe inspect QzorNim today.\n"
            "This sentence contains a misspelld word.\nThis is the the simple result.\n"
            "This is a short sentence.  This is another short sentence.\nMisspelld follows.\n")
    with workspace("rules.typ", text, opts, profile=HARPER) as s:
        current = findings(s)
        assert len(current) == 5, current
        change(s, "Harper rules", '{"NoFrenchSpaces":true}')
        changed = findings(s)
        assert len(changed) == 6, changed
        change(s, "Harper rules", '{"NoFrenchSpaces":false}')
        assert [r["label"] for _, r in findings(s)] == [r["label"] for _, r in current]
        assert s.source() == text
    print("PASS style rule override creates and retires only its own finding", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    if not options.interactive:
        worker_contract()
    rules(options)
    dictionary(options)
    actions(options)
    boundaries(options)
    prose(options)
