"""Real BibTeX editing with a private profile, local formatter and Problems pane."""
import argparse
from document import workspace, configure, wait_for

RAW = '@misc{z, year=2025, title={Zé}}\n@article{a,title="First", author={X}}\n'
SORTED = '@article{a,\n  author = {X},\n  title = "First",\n}\n@misc{z,\n  title = {Zé},\n  year = 2025,\n}\n'
DUPLICATE = RAW + '@book{Z,title={Different book}}\n'
BAD = RAW + '@book{Z, title={Truncated}\n'
PREFS = {"tex": {"texlab_enabled": False}}


def issues(s, enabled=True):
    report = s.post("wait", "bibliography", 10000)
    assert report["enabled"] == enabled, report
    return [row for row in report["issues"] if "BibTeX" in row["group"]]


def formatter(opts):
    prefs = {**PREFS, "bibliography": {"sort_fields": True, "sort_entries": True}}
    with workspace("format.bib", RAW, opts, profile=prefs) as s:
        assert not issues(s)
        assert s.post("state")["chrome"]["layout"] == "Code"
        assert "bibliography.options" in s.controls()
        s.button("bibliography.options")
        s.key("enter")
        report = s.post("wait", "format")["format"]
        assert report["changed"] and not report["saved"] and report["provider"] == "BibTeX", report
        assert s.source() == SORTED and s.path.read_text() == RAW, s.source()
        s.key("cmd+z")
        assert s.source() == RAW
        s.key("cmd+s")
        report = s.post("wait", "format")["format"]
        assert report["saved"] and s.path.read_text() == SORTED == s.source(), report
        s.key("cmd+z")
        s.key("cmd+a")
        s.trigger("edit.format")
        # A small local bibliography may complete before the next input event.
        interruption = RAW + "% Interrupt\n"
        s.post("paste", interruption)
        report = s.post("wait", "format")["format"]
        assert report["state"] in {"cancelled", "done"} and not report["saved"], report
        assert s.source() == interruption and s.path.read_text() == SORTED, s.source()
        s.restore()
        print("PASS independent sorting, manual format and save, undo, interruption")


def lint(opts):
    with workspace("problems.bib", DUPLICATE, opts, profile=PREFS, files={"body.txt": "Note"}) as s:
        rows = issues(s)
        assert len(rows) == 1 and "Duplicate citation key" in rows[0]["label"], rows
        s.trigger("view.problems")
        if opts.capture:
            s.snapshot("BibTeX duplicate")
        s.button("problem.0")
        assert s.selection() == [DUPLICATE.index("{Z,") + 1, 1], s.selection()
        s.replace(BAD)
        rows = issues(s)
        assert len(rows) == 1 and "Invalid BibTeX" in rows[0]["label"], rows
        s.trigger("edit.format")
        report = s.post("wait", "format")["format"]
        assert report["state"] == "failed" and s.source() == BAD, report
        s.replace(DUPLICATE)
        s.replace(RAW)
        assert not issues(s)
        s.replace(BAD)
        s.post("open", str(s.path.parent / "body.txt"))
        assert not any("BibTeX" in row["group"] for row in s.post("problems")["issues"])
        s.trigger("tabs.previous")
        assert len(issues(s)) == 1
        s.restore()
        print("PASS duplicate jump, syntax failure, no stale results after typing, tab switching and recovery")


def disabled(opts):
    profile = {**PREFS, "bibliography": {"lint": False, "format_on_manual_save": False}}
    with workspace("disabled.bib", DUPLICATE, opts, profile=profile) as s:
        assert not issues(s, False)
        s.replace(RAW)
        s.key("cmd+s")
        report = s.post("wait", "format")["format"]
        assert report["state"] == "disabled" and s.path.read_text() == RAW == s.source(), report
        s.trigger("edit.format")
        assert s.post("wait", "format")["format"]["changed"]
        assert s.source().startswith("@misc{z,\n  year = 2025,\n  title = ")
        s.restore()
        print("PASS independent lint and format-on-save switches, default entry and field order")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    formatter(options)
    lint(options)
    disabled(options)
