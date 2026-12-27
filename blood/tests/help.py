"""Search native help, change a shortcut and verify the updated labels."""

import argparse
from document import configure, workspace, wait_for


def help_journey(opts):
    profile = {"shortcut_overrides": {"edit.undo": "Primary+Ctrl+Z"}}
    with workspace("guide.txt", "A document\n", opts, profile=profile) as s:
        s.trigger("application.help")
        wait_for("Settings help", lambda: s.focused("Settings"))
        assert len(s.post("topics")["topics"]) >= 12
        s.post("text", "  branches  UNDO")
        assert s.post("topics")["topics"] == ["Recover an earlier edit"]
        assert "Cmd+Ctrl+Z" in s.controls()["help.edit.undo"]["hint"]
        s.button("help.edit.undo")
        wait_for("Undo shortcut editor", lambda: s.menu_open("Undo"))
        s.post("text", "Disable")
        s.key("enter")
        wait_for("updated binding", lambda: "Unassigned" in s.controls()["help.edit.undo"]["hint"])
        s.key("cmd+a")
        s.post("text", "unrelated topic")
        assert s.post("topics")["topics"] == []
        s.key("cmd+a")
        s.post("text", "DOLLAR mitex")
        assert s.post("topics")["topics"] == ["Write TeX in Typst"]
        s.post("resize", 480, 320)
        assert "help.editor.toggle_tex_mode" in s.controls()
        if opts.capture:
            s.snapshot("help narrow")
        s.key("escape")
        s.trigger("application.settings")
        s.button("settings.help")
        wait_for("Settings ? help", lambda: len(s.post("topics")["topics"]) >= 12)
        s.post("wheel", 0, 8000)
        assert "help.view.terminal" in s.controls()
        s.post("wheel", 0, -8000)
        if opts.capture:
            s.snapshot("help")
        s.key("escape")
        assert s.source() == s.path.read_text()
    print("PASS Help & Tips search, shortcut updates, keyboard, width and scroll", flush=True)


if __name__ == "__main__":
    help_journey(configure(argparse.ArgumentParser()))
