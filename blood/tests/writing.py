"""LTeX+ actions and the shared personal dictionary through Blood UI."""
import argparse
import json

from document import configure, wait_for, workspace

PROFILE = {"ltex": {"enabled": True}}


def findings(s):
    state = s.post("wait", "writing", 60000)
    return [(i, row) for i, row in enumerate(state["issues"]) if "LTeX+" in row["group"]]


def change(s, title, value=None):
    document = s.post("state")["window"]["title"]
    s.key("cmd+shift+p")
    wait_for("Commands", lambda: s.menu_open("Commands"))
    s.post("text", title)
    s.key("enter")
    if value is not None:
        field = "user_dictionary"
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
    text = "😀 This misspelld contains a apple from the the tree.\n"
    with workspace("words.typ", text, opts, profile=PROFILE) as s:
        s.trigger("view.problems")
        rows = findings(s)
        assert len(rows) == 3, rows
        single, = [i for i, row in rows if "article" in row["label"] or "apple" in row["label"]]
        spell, = [i for i, row in rows if "misspelld" in row["label"]]
        s.post("focus", "source")
        s.select(0)
        for _ in range(2):
            s.key("cmd+semicolon")
            assert s.selection() == [text.index("misspelld") + 1, 9]
        s.button(f"problem.{spell}")
        assert s.selection() == [text.index("misspelld") + 1, 9]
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
        s.post("text", "misspelled")
        s.key("enter")
        assert s.source() == text.replace("misspelld", "misspelled")
        s.key("cmd+z")
        findings(s)
        s.button(f"writing.add.{spell}")
        assert len(findings(s)) == 2
        change(s, "User dictionary", "")
        assert len(findings(s)) == 3
        change(s, "LTeX+ grammar checks")
        assert not findings(s)
        change(s, "LTeX+ grammar checks")
        assert len(findings(s)) == 3
        assert s.source() == s.path.read_text() == text
    print("PASS Unicode, single and batch fixes, alternatives, undo, dictionary and disable/re-enable", flush=True)


def boundaries(opts):
    for ext, comment in [("typ", "//"), ("tex", "%")]:
        sentence = "This sentnce repeats the the word.\n"
        test = sentence + comment + " ttt: off\n" + sentence + comment + " ttt: on\n" + sentence
        with workspace("guards." + ext, test, opts, profile=PROFILE) as s:
            assert len(findings(s)) == 4
            s.replace(test.replace("ttt:", "test:"))
            assert len(findings(s)) == 6
            s.restore()
    print("PASS writing diagnostics respect comment controls", flush=True)


def dictionary(opts):
    first = "The sentnce includes a apple.\n"
    second = "A diffrent document.\n"
    profile = {**PROFILE, "harper_dictionary": "Aardwolf\n", "english_grammar": True}
    with workspace("one.typ", first, opts, files={"two.typ": second}, profile=profile) as s:
        prefs = s.path.parent / "prefs/app.ron"

        def settings():
            return json.loads(json.loads(prefs.read_text())["tiptoptyp.settings.v1"])

        def words():
            values = settings()
            return values.get("user_dictionary", values.get("harper_dictionary", ""))

        def ltex_processes():
            return sum(g["processes"] for g in s.post("memory")["groups"] if g["name"] == "LTeX+")

        assert len(findings(s)) == 2 and ltex_processes() == 1
        s.trigger("file.new_window")
        wait_for("new window", lambda: len(s.post("windows")["windows"]) >= 2)
        s.post("open", str(s.path.with_name("two.typ")))
        wait_for("second window", lambda: s.focused("two.typ"))
        assert len(findings(s)) == 1 and ltex_processes() == 2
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
        assert words() == "Aardwolf\n" and "dictionary.add" in s.controls()
        if opts.capture:
            s.snapshot("Personal dictionary")
        s.key("enter")
        wait_for("shared dictionary", lambda: words() == "Aardwolf\ndiffrent\nsentnce\n")
        assert not {"harper_dictionary", "english_grammar"}.intersection(settings())
        s.key("escape")
        assert not findings(s)
        assert s.source() == second == s.path.with_name("two.typ").read_text()
        s.trigger("window.close")
        wait_for("first window", lambda: s.focused("one.typ"))
        issues = findings(s)
        assert ltex_processes() == 1
        assert len(issues) == 1 and "article" in issues[0][1]["label"], issues
        assert first == s.source() == s.path.read_text()
    print("PASS cross-window personal dictionary checklist, explicit commit and retained grammar", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    dictionary(options)
    actions(options)
    boundaries(options)
