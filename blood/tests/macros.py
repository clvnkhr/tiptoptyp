"""Drive the original local TeX refactor fixture through Blood UI responders."""
import argparse
import sys

from document import ROOT, workspace, configure, wait_for

sys.path.insert(0, str(ROOT / "scripts"))
import desktop_ui_tex_refactor_journeys as original

TEXT = original.REFACTOR_WORKING
CONFIG = {"tex": {"formatter": "disabled"}, "preview_follow_edits": False}


def quick(s, at, length=0):
    s.select(at, length)
    s.key("cmd+period")
    wait_for("quick actions", lambda: s.menu_open("TeX Quick Fix"))
    return {c["hint"] for c in s.post("controls")["controls"] if c["name"].startswith("menu.item.")}


def review(s, expected, apply="Apply"):
    wait_for("review", lambda: s.focused("Review changes"))
    if apply == "enter":
        s.key("enter")
    else:
        s.button(apply)
    wait_for("editor", lambda: not s.focused("Review changes"))
    after = s.source()
    assert after == expected, (after, expected)
    assert s.path.read_text() == TEXT


def undo(s):
    s.key("cmd+z")
    assert s.source() == TEXT


def inline(opts):
    with workspace("inline.tex", TEXT, opts, profile=CONFIG) as s:
        s.renderer("PDFium")
        for key, text, target in [
            ("1", r"\sq{ab}", original.REFACTOR_INLINE),
            ("2", r"\sq{ab}", original.REFACTOR_ALL),
            ("1", r"\term x_i", original.REFACTOR_BOUNDARY),
        ]:
            options = quick(s, TEXT.index(text) + 2)
            assert "Inline command…" in options and "Inline all uses in this file…" in options, options
            if opts.capture and key == "2":
                s.snapshot("macro actions")
            s.key(key)
            review(s, target, "enter" if key == "1" else "Apply")
            s.renderer("PDFium")
            undo(s)
        for value in (r"\sq{raw}", r"\sq{comment}"):
            options = quick(s, TEXT.index(value) + 2)
            assert not any(a.startswith("Inline") for a in options), options
            s.key("escape")
            assert s.source() == TEXT
    print("PASS one use, all uses, separating control words, comment and verbatim guards", flush=True)


def extract(opts):
    with workspace("extract.tex", TEXT, opts, profile=CONFIG) as s:
        s.renderer("PDFium")
        fragment = original.REFACTOR_FRAGMENT
        at = TEXT.index(fragment)
        options = quick(s, at, len(fragment))
        assert "Define command from selection…" in options, options
        s.key("3")
        wait_for("definition", lambda: s.focused("Define command"))
        assert s.post("definition")["definition"] == original.REFACTOR_DEFAULT_DEFINITION
        s.post("text", "besov")
        assert s.post("definition")["definition"] == original.REFACTOR_NAMED_DEFINITION
        s.button("Preview")
        review(s, TEXT, "Cancel")
        quick(s, at, len(fragment))
        s.key("3")
        wait_for("rename", lambda: s.focused("Define command"))
        selected = s.post("definition")
        s.post("text", r"\besov")
        assert s.post("definition")["definition"] == original.REFACTOR_NAMED_DEFINITION
        s.key("cmd+z")
        assert s.post("definition") == selected
        s.key("cmd+shift+z")
        assert s.post("definition")["definition"] == original.REFACTOR_NAMED_DEFINITION
        for i, (before, token, after) in enumerate([
            (original.REFACTOR_NAMED_DEFINITION, "^s", original.REFACTOR_ONE_ARGUMENT),
            (original.REFACTOR_ONE_ARGUMENT, "{p", original.REFACTOR_DEFINITION),
        ]):
            offset = before.index(token) + 1
            if i == 0:
                points = []
                for end in (offset, offset + 1):
                    s.post("select", end, 0)
                    cursor = s.post("ime")
                    assert cursor["enabled"] and cursor["selection"] == [end, end]
                    points.extend([cursor["x"], cursor["y"] + cursor["height"]/2])
                s.post("drag", *points)
            else:
                s.post("select", offset + 1, 0)
                s.key("shift+left")
            assert s.post("definition")["selection"] == [offset, 1], s.post("definition")
            if opts.capture and i == 1:
                s.snapshot("make argument")
            s.button("Make argument")
            assert s.post("definition")["definition"] == after
        s.key("enter")
        if opts.capture:
            wait_for("review", lambda: s.focused("Review changes"))
            s.snapshot("extracted changes")
        review(s, original.REFACTOR_EXTRACTED, "enter")
        s.renderer("PDFium")
        undo(s)
        for name in ("alpha", "besov"):
            fragment = "B^s_{p,q}"
            quick(s, TEXT.index(fragment), len(fragment))
            s.key("3")
            wait_for("protected definition", lambda: s.focused("Define command"))
            s.key("cmd+a")
            declaration = rf"\newcommand{{\{name}}}[3]{{B^{{#1}}_{{#2,#3}}}}"
            s.post("paste", declaration)
            s.key("enter")
            if name == "alpha":
                wait_for("reserved name rejected", lambda: s.focused("Define command"))
                s.key("escape")
                assert s.source() == TEXT
                continue
            changed = TEXT.replace(fragment, r"\besov{s}{p}{q}").replace(r"B^s_{p,1}", r"\besov{s}{p}{1}")
            changed = changed.replace(r"B^t_{q,1}", r"\besov{t}{q}{1}")
            review(s, changed.replace(r"\begin{document}", declaration + "%\n\\begin{document}", 1))
            s.renderer("PDFium")
            undo(s)
    print("PASS draft name, drag, shift-selection, 2 and 3 parameters, collision, review cancellation and undo", flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    tests = {"inline": inline, "extract": extract}
    p.add_argument("--only", choices=tests)
    cfg = configure(p)
    for case in [cfg.only] if cfg.only else tests:
        tests[case](cfg)
