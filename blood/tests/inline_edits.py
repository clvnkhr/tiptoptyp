"""Exercise the non-modal name, navigation and preference fields through Blood's UI inbox."""
import argparse
from document import configure, wait_for, workspace
from settings_search import prefs


def begin(s, name):
    s.key("cmd+f")
    s.post("text", name)
    s.key("enter")
    wait_for(name, lambda: s.post("settings")["focus"] == "settings.value." + name)
    assert s.focused("Settings") and not s.post("state")["modal"]
    assert s.post("ime")["enabled"]


def trial(opts):
    original = "= Here\nsecond\nthird\n"
    profile = {"auto_save": False, "code_font_weight": 400, "ltex": {"enabled": False}}
    with workspace("Inline.typ", original, opts, profile=profile) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.key("cmd+comma")
        wait_for("Settings", lambda: s.focused("Settings"))
        begin(s, "code_font_weight")
        s.post("text", "600")
        s.key("cmd+z")
        s.key("cmd+shift+z")
        s.key("enter")
        wait_for("new weight", lambda: prefs(s)["code_font_weight"] == 600)
        begin(s, "code_font_weight")
        s.post("text", "9999")
        s.key("enter")
        assert s.post("settings")["issue"] and prefs(s)["code_font_weight"] == 600
        if opts.capture:
            s.snapshot("inline range validation")
        s.key("cmd+a")
        s.post("text", "500")
        s.post("window", "deactivate")
        s.post("window", "activate", "settings")
        wait_for("retained value", lambda: s.post("settings")["focus"] == "settings.value.code_font_weight")
        s.key("enter")
        wait_for("recovered weight", lambda: prefs(s)["code_font_weight"] == 500)
        begin(s, "indentation_guide_character")
        s.post("preedit", "あ")
        s.post("commit", "│")
        s.key("enter")
        wait_for("guide character", lambda: prefs(s).get("indentation_guide_character") == "│")
        begin(s, "vim_key_bindings")
        s.post("text", "{")
        s.key("cmd+enter")
        assert s.post("settings")["issue"] and "vim_key_bindings" not in prefs(s)
        s.key("cmd+a")
        s.post("text", '{"insert:jk":"<Esc>"}')
        s.button("settings.accept")
        wait_for("saved mapping", lambda: prefs(s).get("vim_key_bindings") == {"insert:jk": "<Esc>"})
        begin(s, "harper_dictionary")
        s.post("text", "One\nTwo")
        if opts.capture:
            s.snapshot("inline dictionary")
        s.button("settings.cancel")
        assert "harper_dictionary" not in prefs(s)
        s.key("cmd+w")
        wait_for("back to source", lambda: s.focused(s.path.name))
        print("PASS numeric validation, local undo, blur, IME commit, inline JSON and multi-line cancel")
        s.trigger("editor.goto_line")
        wait_for("inline goto", lambda: s.menu_open("Go to line"))
        s.post("text", "0")
        s.key("enter")
        assert s.menu_open("Go to line")
        s.key("cmd+a")
        s.post("text", "3")
        s.key("enter")
        wait_for("line three", lambda: s.selection() == [original.index("third"), 0])
        s.trigger("file.rename")
        wait_for("inline name", lambda: s.menu_open("Rename file"))
        s.post("text", "Draft")
        assert s.post("menu")["menu"]["query"] == "Draft.typ"
        if opts.capture:
            s.snapshot("inline rename")
        s.key("cmd+a")
        s.post("text", "../Moved.typ")
        s.key("enter")
        assert s.menu_open("Rename file") and s.path.read_text() == original
        s.post("window", "deactivate")
        s.post("window", "activate")
        assert s.post("menu")["menu"] is None
        s.trigger("file.duplicate")
        wait_for("duplicate", lambda: s.menu_open("Duplicate file"))
        s.post("text", "Copy")
        s.key("enter")
        dest = s.path.with_name("Copy.typ")
        wait_for("copy", lambda: dest.exists() and dest.read_text() == original)
        assert s.path.read_text() == s.source() == original
        print("PASS navigation, basename selection, invalid names, ownership loss and independent copy")


if __name__ == "__main__":
    trial(configure(argparse.ArgumentParser()))
