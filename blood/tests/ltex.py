"""Check the actual bundled local LTeX+ server and matched JRE via private UI sessions."""
import argparse
from pathlib import Path
import shlex
import tempfile
from document import ROOT, workspace, configure, wait_for
from writing import change

ENV = {"JAVA_HOME": "/no/java", "JAVACMD": "/no/java/bin/java", "PATH": "/usr/bin:/bin"}
MATH = (ROOT / "tests/fixtures/ltex/typst-mathematical-prose.typ").read_text()
START = "This are a simple result.\n"
TEX = "\\documentclass{article}\n\\begin{document}\n" + START + "\\end{document}\n"


def rows(s, enabled=True):
    report = s.post("wait", "writing", 60000)
    assert report["ltex"] == enabled, report
    return [(i, r) for i, r in enumerate(report["issues"]) if "LTeX+" in r["group"]]


def check(s, original):
    found = rows(s)
    assert found and any(r["buttons"] for _, r in found), found
    details = s.post("writing")["writing"]
    assert details["phase"] == "finished" and details["server"] == "ready"
    assert any(r["code"] == "PLURAL_VERB_AFTER_THIS" and r["suggestions"] == ["is"] and r["alternative"]
               and r["key"] == details["key"] for r in details["findings"]), details
    print("Mapped", s.post("state")["window"]["title"], len(found), "grammar suggestions", flush=True)
    s.button(f"problem.{found[0][0]}")
    start, size = s.selection()
    assert start >= original.index("This are") and 0 < size <= 8
    corrected = original.replace("This are", "This is")
    s.trigger("edit.autofix")
    assert s.post("wait", "autofix")["autofix"]["fixes"] == 0 and s.source() == original
    verb, = [i for i, r in rows(s) if "Did you mean: 'is'" in r["label"]]
    s.button(f"writing.fix.{verb}")
    assert s.source() == corrected
    stale = s.post("problems")["issues"]
    assert any("LTeX+" in r["group"] and "updating" in r["group"] and not r["buttons"] for r in stale), stale
    assert not rows(s)
    clean = s.post("writing")["writing"]
    assert not clean["findings"] and clean["request"] != details["request"]
    s.replace(original)
    assert rows(s)


def server(opts):
    with workspace("simple.typ", START, opts, files={"sample.tex": TEX, "math.typ": MATH}, env=ENV) as s:
        s.trigger("view.problems")
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        check(s, START)
        if opts.capture:
            s.snapshot("LTeX+ corrections")
        initial = s.post("state")["owner"]
        s.post("open", str(s.path.with_name("sample.tex")))
        wait_for("TeX", lambda: s.focused("sample.tex"))
        tex = s.post("state")
        assert tex["owner"] != initial and tex["chrome"]["preview_owner"] == initial
        s.trigger("tabs.use_for_preview")
        wait_for("TeX preview owner", lambda: s.post("state")["chrome"]["preview_owner"] == tex["owner"])
        s.renderer("PDFium")
        check(s, TEX)
        s.post("open", str(s.path.with_name("math.typ")))
        wait_for("math", lambda: s.focused("math.typ"))
        found = rows(s)
        assert len(found) == 3 and all(row["detail"] == "math.typ:20" for _, row in found), found
        corrected = MATH.replace("This are a test. We has two result.", "This is a test. We have two results.")
        s.replace(corrected)
        clean = rows(s)
        assert not clean, clean
        s.replace(MATH)
        assert rows(s)
        change(s, "LTeX+ grammar checks")
        assert not rows(s, False)
        assert s.path.read_text() == START and s.path.with_name("sample.tex").read_text() == TEX
        assert s.path.with_name("math.typ").read_text() == s.source() == MATH
    print("PASS bundled LTeX+ grammar, quick fixes, stale rows, recovery and mathematical prose", flush=True)


def automatic(opts):
    text = ("This are an example. The next sentence gives the reader enough "
            "English text to detect the language of the document.\n")
    profile = {"english_grammar": False, "ltex": {"enabled": True, "follow_document_language": False,
               "configuration": {"language": "auto", "completionEnabled": True}}}
    with workspace("auto.typ", text, opts, profile=profile) as s:
        s.trigger("view.problems")
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        check(s, text)
        assert s.path.read_text() == text
    print("PASS automatic language detection, correction and recheck without saving", flush=True)


def autofix(opts):
    test = "This is a apple with the the stem.\n"
    corrected = "This is an apple with the the stem.\n"
    profile = {"english_grammar": True, "autofix_on_manual_save": True,
               "ltex_autofix_rules": {"excluded_rules": "english_word_repeat_rule"}}
    with workspace("language.typ", test, opts, profile=profile) as s:
        s.trigger("view.problems")
        state = s.post("wait", "writing", 60000)
        assert state["harper"] and state["ltex"]
        snapshot = s.post("memory")
        amounts = {row["name"]: row["bytes"] for row in snapshot["groups"]}
        assert amounts["LTeX+"] > 0 and amounts["Harper"] > 0 and amounts["Editor"] > 0
        assert snapshot["total_bytes"] == sum(amounts.values())
        for provider in ("Harper", "LTeX+"):
            assert any(provider in row["group"] for row in state["issues"]), state
        s.post("focus", "source")
        s.trigger("edit.autofix")
        result = s.post("wait", "autofix")["autofix"]
        assert result["fixes"] == 1 and s.source() == corrected, (result, s.source())
        s.key("cmd+z")
        assert s.source() == test
        rows(s)
        s.key("cmd+s")
        result = s.post("wait", "autofix")["autofix"]
        assert result["saved"] and result["fixes"] == 1, result
        assert s.path.read_text() == s.source() == corrected
        s.trigger("application.settings")
        wait_for("Settings", lambda: s.focused("Settings"))
        s.button("Autofixing")
        s.button("LTeX+ · grammar")
        s.key("escape")
        s.replace(test)
        assert rows(s)
        s.trigger("edit.autofix")
        assert s.post("wait", "autofix")["autofix"]["fixes"] == 0 and s.source() == test
        s.replace(corrected)
    print("PASS concurrent providers, filtered LTeX+ document and manual-save corrections, category control", flush=True)


def custom(opts):
    from subprocess import check_output
    root = ROOT / "blood"
    base = check_output(["sh", root / "services/ltex.sh", "prepare"], text=True).strip()
    java = base + "/jdk-25.0.5.1+2"
    custom = {"mode": "Custom", "executable": base + "/bin/ltex-ls-plus",
              "command": {"environment": '{"JAVA_HOME":"' + java + '","JAVACMD":"' + java + '/bin/java"}'}}
    with workspace("external.tex", TEX, opts, profile={"ltex": custom}) as s:
        s.trigger("view.problems")
        s.post("focus", "source")
        s.replace(TEX.replace("This are", "This is"))
        s.replace(TEX)
        assert rows(s)
        s.replace("% !TeX spellcheck = none\n" + TEX)
        assert not rows(s)
        s.restore()
        assert rows(s)
    print("PASS custom LTeX+ launcher, explicit environment, TeX spellcheck suppression and recovery", flush=True)


def restart(opts):
    with tempfile.TemporaryDirectory(prefix="ttt grammar ") as tmp:
        launcher = Path(tmp) / "server.sh"
        launcher.write_text("exit 1\n")
        user = {"mode": "Custom", "executable": "/bin/sh", "command": {"argv": shlex.quote(str(launcher))}}
        with workspace("restart.typ", START, opts, profile={"ltex": user}) as s:
            s.trigger("view.problems")
            wait_for("Failed launcher", lambda: s.post("writing")["writing"]["server"] == "failed")
            before = s.post("writing")["writing"]
            assert before["error"] and not before["findings"]
            script = ROOT / "blood/services/ltex.sh"
            launcher.write_text("exec /bin/sh " + shlex.quote(str(script)) + " serve\n")
            change(s, "Restart LTeX+")
            assert rows(s)
            current = s.post("writing")["writing"]
            assert current["request"] != before["request"] and current["key"] == before["key"]
            assert not current["error"] and s.source() == START
    remote = {"configuration": {"languageToolHttpServerUri": "http://localhost:8081"}}
    with workspace("offline.typ", START, opts, profile={"ltex": remote}) as s:
        wait_for("Blocked remote grammar", lambda: s.post("writing")["writing"]["phase"] == "finished")
        state = s.post("writing")["writing"]
        assert "isolated" in state["error"] and state["server"] == "stopped"
    print("PASS failed custom launch, Retry and isolation of remote grammar settings", flush=True)


def idle(opts):
    with workspace("retire.typ", START, opts, profile={"ltex": {"idle_timeout_seconds": 2}}) as s:
        s.trigger("view.problems")
        found = rows(s)
        before = s.post("writing")["writing"]
        assert len(found) == 2 and before["server"] == "ready"
        s.button("panel.activity")
        s.button("activity.memory")
        sample = s.post("panel")["memory"]
        assert any(g["name"] == "LTeX+" for g in sample["groups"]), sample
        wait_for("Java release", lambda: s.post("writing")["writing"]["server"] == "stopped")
        from runtime import process_footprints
        wait_for("Java exit", lambda: all(n != "java" for n, _ in process_footprints(s.app.pid, names=True)))
        assert all(g["name"] != "LTeX+" for g in s.post("memory")["groups"])
        assert s.post("panel")["memory"] == sample
        s.button("memory.refresh")
        assert all(g["name"] != "LTeX+" for g in s.post("panel")["memory"]["groups"])
        s.button("panel.problems")
        assert before["findings"] == s.post("writing")["writing"]["findings"]
        verb, = [i for i, r in rows(s) if "Did you mean: 'is'" in r["label"]]
        s.button(f"writing.fix.{verb}")
        assert s.source() == START.replace("This are", "This is")
        assert not rows(s)
        assert s.post("writing")["writing"]["request"] != before["request"]
        s.restore()
    print("PASS Java idle release retains suggestions and restarts on the next document change", flush=True)


def journals(opts):
    text = "@article{entry,\n  title = {This are a paper.},\n  journal = {This are a journal.},\n}\n"
    with workspace("journals.bib", text, opts) as s:
        s.trigger("view.problems")
        issues = rows(s)
        assert issues and {r["detail"] for _, r in issues} == {"journals.bib:2"}, issues
        change(s, "Check journal fields in BibTeX")
        issues = rows(s)
        assert {r["detail"] for _, r in issues} == {"journals.bib:2", "journals.bib:3"}, issues
        assert s.source() == text
    print("PASS Bibliography titles, journal opt-in and exact BibTeX locations", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    server(options)
    automatic(options)
    autofix(options)
    custom(options)
    restart(options)
    idle(options)
    journals(options)
