"""Exercise TeX Quick Fix, parser fixes and each save trigger without system input."""
import argparse
from pathlib import Path
import sys
import tempfile
from document import ROOT, workspace, configure, wait_for

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_autofix_journeys import AUTOFIX_SOURCE as SOURCE, AUTOFIX_EXPECTED as EXPECTED

DEFAULT = {"tex": {"formatter": "disabled", "build_enabled": False}, "auto_save": False}


def result(s):
    return s.post("wait", "autofix", 10000)["autofix"]


def explicit(opts):
    with workspace("fix.tex", SOURCE, opts, profile=DEFAULT) as s:
        s.key("cmd+period")
        wait_for("quick fix", lambda: s.menu_open("TeX Quick Fix"))
        assert "Non-breaking spaces before references" in [c["hint"] for c in s.controls().values()]
        if opts.capture:
            s.snapshot("quick fix")
        s.key("r")
        info = result(s)
        assert info["fixes"] == 2 and info["state"] == "done", info
        assert s.source() == EXPECTED, repr(s.source())
        s.key("cmd+period")
        wait_for("idempotent quick fix", lambda: s.menu_open("TeX Quick Fix"))
        assert s.post("menu")["menu"]["count"] == 0
        s.key("escape")
        assert result(s)["state"] == "cancelled"
        s.key("cmd+z")
        assert s.source() == SOURCE
        s.key("cmd+alt+shift+f")
        assert result(s)["fixes"] == 2 and s.source() == EXPECTED
        revision = s.post("source")["revision"]
        s.trigger("edit.autofix")
        assert result(s)["fixes"] == 0 and s.post("source")["revision"] == revision
        s.key("cmd+z")
        assert s.path.read_text() == s.source() == SOURCE
        s.key("cmd+shift+z")
        assert s.source() == EXPECTED
        s.key("cmd+z")
    print("PASS reference ties, protected regions, quick keys, idempotence, undo and redo", flush=True)


def parser(opts):
    source = "α... text.\n$x^{2}$\n$$y$$\n\\[\na\n  \nb\n\\]\n"
    with workspace("rules.tex", source, opts, profile=DEFAULT) as s:
        s.trigger("edit.autofix")
        info = result(s)
        assert info["fixes"] == 3 and info["state"] == "done", info
        assert s.source() == "α\\dots text.\n$x^{2}$\n\\[y\\]\n\\[\na\n  %\nb\n\\]\n", repr(s.source())
        s.key("cmd+z")
        assert s.path.read_text() == s.source() == source
    disabled = {**DEFAULT, "autofix": {"enabled": ["redundant-script-braces"]}}
    with workspace("disabled.tex", SOURCE + "$x^{2}$", opts, profile=disabled) as s:
        s.key("cmd+period")
        wait_for("only enabled", lambda: s.menu_open("TeX Quick Fix"))
        s.key("r")
        assert s.menu_open("TeX Quick Fix")
        s.key("b")
        assert result(s)["fixes"] == 1 and s.source() == SOURCE + "$x^2$"
        s.key("cmd+z")
    print("PASS Badness on stdin, paired edits, Unicode, display paragraphs and rule selection", flush=True)


def save(opts):
    for manual, automatic in ((False, False), (True, False), (False, True)):
        profile = {**DEFAULT, "auto_save": automatic, "auto_save_delay_ms": 250,
                   "autofix_on_manual_save": manual, "autofix_on_autosave": automatic}
        with workspace("save.tex", "Original", opts, profile=profile, extra=("--autosave",)) as s:
            s.replace(SOURCE)
            if not automatic:
                s.key("cmd+s")
            expected = EXPECTED if automatic or manual else SOURCE
            wait_for("exact autosave or manual save", lambda: s.path.read_text() == expected)
            # Replacement precedes the directory sync and editor receipt.
            assert s.post("wait", "save", 10000)["saved"]
            assert s.source() == expected
            assert not s.post("state")["chrome"]["tabs"][0]["dirty"]
            if automatic or manual:
                assert result(s)["saved"]
    print("PASS independent autofix on manual and automatic save", flush=True)


def settings(opts):
    with workspace("settings.tex", SOURCE, opts, profile=DEFAULT) as s:
        for count in (0, 2):
            s.key("cmd+comma")
            wait_for("Settings", lambda: s.focused("Settings"))
            s.key("cmd+a")
            s.post("text", "eqref")
            s.key("enter")
            assert s.post("settings")["focus"] == "settings.autofix.rule.reference-ties"
            s.key("space")
            s.key("cmd+w")
            wait_for("editor", lambda: s.focused("settings.tex"))
            s.trigger("edit.autofix")
            info = result(s)
            assert info["fixes"] == count, info
        assert s.source() == EXPECTED
        s.key("cmd+z")
    print("PASS toggling the actual reference rule in Settings", flush=True)


def cancel(opts):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "slow"
        path.write_text("#!/bin/sh\ncat >/dev/null\nsleep 0.6\nprintf '[]'\n")
        path.chmod(0o700)
        with workspace("stale.tex", SOURCE, opts, profile={**DEFAULT, "tex": {**DEFAULT["tex"], "lint": False}},
                       env={"TIPTOPTYP_BADNESS": str(path)}) as s:
            s.trigger("edit.autofix")
            s.select(0)
            s.post("text", "% edited\n")
            assert result(s)["state"] == "cancelled"
            assert s.source() == "% edited\n" + SOURCE
            s.key("cmd+z")
            s.trigger("edit.autofix")
            s.key("cmd+n")
            s.key("cmd+w")
            assert result(s)["state"] == "cancelled" and s.source() == SOURCE
    print("PASS cancellation on typing and tab departure", flush=True)


if __name__ == "__main__":
    tests = dict(explicit=explicit, parser=parser, save=save, cancel=cancel, settings=settings)
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", action="append", choices=tests)
    args = configure(ap)
    for name in args.only or tests:
        tests[name](args)
