"""Check clickable Typst diagnostics and independent raw compiler output."""
import argparse
from document import configure, workspace, wait_for
from sticky import units
from line_errors import line_errors

SOURCE = '''#set text(font: "Missing Face A")
🚲β #text(font: "Missing Face B")[A title]
'''
CLEAN = "= New heading\nPlain text.\n"


def exercise(opts):
    profile = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False}
    with workspace("Warnings.typ", SOURCE, opts, profile=profile) as s:
        engine = "Tinymist" if opts.interactive else "PDFium"
        s.renderer(engine)
        s.trigger("view.problems")

        def warnings():
            result = s.post("problems")
            assert not result["compiler"]
            rows = [i for i in result["issues"] if "unknown font family" in i["label"]]
            if len(rows) != 2:
                return False
            assert {i["detail"] for i in rows} == {"Warnings.typ:1", "Warnings.typ:2"}
            assert all(i["group"].startswith("Warning") for i in rows)
            return rows

        wait_for("two warnings", warnings)
        if opts.capture:
            s.snapshot("Typst warnings")
        for i in range(2):
            s.trigger("build.compile")
            assert s.post("wait", "export", 20000)["exported"]
            assert s.post("state")["chrome"]["pdf"]["state"] == "Saved"
            assert warnings()
            panel = s.post("panel")
            needle = '"Missing Face ' + ("A" if i == 0 else "B") + '"'
            row = next(j for j, item in enumerate(panel["rows"]) if item["row"]["detail"] == f"Warnings.typ:{i+1}")
            s.button(f"problem.{row}")
            assert s.selection() == [units(SOURCE[:SOURCE.index(needle)]), len(needle)], s.selection()
            assert s.source() == SOURCE
        s.replace(CLEAN)
        s.renderer(engine)
        wait_for("old warnings cleared", lambda: not s.post("problems")["issues"])
        s.key("cmd+z")
        s.renderer(engine)
        wait_for("restored source warnings", warnings)
        assert s.path.read_text() == s.source() == SOURCE
        print("PASS", engine, "clickable warnings, Unicode columns, two successful exports, edit and undo")


def hover(s, pos):
    s.select(units(s.source()[:pos]))
    p = s.post("ime")
    s.post("hover", p["x"] + 2, p["y"] + 4)
    wait_for("diagnostic card", lambda: s.post("tooltip")["card"])
    return s.post("tooltip")["card"]


def failures(opts):
    profile = {"auto_save": False, "ltex": {"enabled": False}, "english_grammar": False,
               "hover_delay_ms": 75, "unicode_warnings": True}
    engine = "Tinymist" if opts.interactive else "PDFium"
    src = "= Syntax\n\n🚲β #let size = #42\n"
    with workspace("Syntax.typ", src, opts, files={"clean.typ": CLEAN}, profile=profile) as s:
        def errors():
            rows = s.post("problems")["issues"]
            return len(rows) == 2 and all(row["group"].startswith("Error") and "updating" not in row["group"]
                                          and row["detail"] == "Syntax.typ:3" for row in rows)

        wait_for("located errors", errors)
        s.trigger("view.problems")
        s.post("focus", "source")
        at = src.index("#42")
        first = hover(s, at)
        assert first["severity"] == 1 and "is not valid in code" in first["text"], first
        s.key("escape")
        s.trigger("build.compile")
        wait_for("failed export", lambda: s.post("problems")["compiler"])
        assert errors()
        raw = s.post("problems")["compiler"]
        assert len(raw) == 2 and all("3:" in message and ": error:" in message for message in raw), raw
        rows = s.post("panel")["rows"]
        assert len(rows) == 2 and all(r["source"] == "Typst" for r in rows), rows
        i = next(i for i,r in enumerate(rows) if "is not valid in code" in r["row"]["label"])
        s.button(f"problem.{i}")
        assert s.selection() == [units(src[:at]), 1], s.selection()
        assert hover(s, at)["text"] == first["text"]
        if opts.capture:
            s.snapshot("Linked compiler error")
        s.post("open", str(s.path.parent / "clean.typ"))
        assert s.source() == CLEAN and not s.post("tooltip")["card"]
        s.key("cmd+w")
        assert s.source() == src
        s.post("focus", "source")
        s.replace(CLEAN)
        assert not s.post("tooltip")["card"]
        s.trigger("build.compile")
        assert s.post("wait", "export", 20000)["exported"]
        s.renderer(engine)
        wait_for("old errors cleared", lambda: not s.post("problems")["issues"])
        assert not s.post("problems")["compiler"]
        s.key("cmd+z")
        wait_for("restored errors", errors)
        assert s.path.read_text() == s.source() == src
        print("PASS", engine, "UTF-16 error jump, deduplicated hints, raw failure, tab switch, recovery and undo")

    src = "= Unicode\n\nA\u200bword.\n"
    with workspace("Zero.typ", src, opts, profile=profile) as s:
        s.renderer(engine)
        wait_for("zero-width annotation", lambda: s.post("problems")["issues"])
        card = hover(s, src.index("\u200b"))
        assert card["title"] == "Unicode" and "U+200B" in card["text"], card
        s.post("text", "x")
        assert not s.post("tooltip")["card"]
        s.key("cmd+z")
        assert s.source() == src
        print("PASS", engine, "zero-width annotation has a hover target and dismisses on edit")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    exercise(options)
    failures(options)
    line_errors(options)
