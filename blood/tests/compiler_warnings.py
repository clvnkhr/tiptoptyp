"""Successful Typst builds keep clickable warnings without publishing a failure."""
import argparse
from document import configure, workspace, wait_for
from sticky import units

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


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
