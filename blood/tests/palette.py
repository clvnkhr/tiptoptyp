"""Command discovery and target ownership through real hidden window input."""
import argparse
from pathlib import Path

from document import configure, wait_for, workspace
from explorer import menu as choose_file
from menus import menu, closed
from preview_find import PAPER
from settings_links import landed, targets
from shelves import order
from terminal import start, terminal
from window_alignment import PROFILE


def search(s, text, wanted=None, enabled=True):
    s.key("cmd+shift+p")
    wait_for("command chooser", lambda: s.menu_open("Commands"))
    if text:
        s.post("text", text)
    m = menu(s, "Commands")
    assert len(set(m["results"])) == m["count"] == len(m["results"])
    if wanted:
        assert m["selected"] == wanted, (text, m["results"][:6], m["reason"])
        assert (wanted in m["enabled"]) == enabled and bool(m["reason"]) != enabled, (text, m["reason"])
    return m


def act(s, text, wanted=None):
    search(s, text, wanted or text)
    s.key("enter")


def denied(s, text, wanted=None, capture=""):
    before = search(s, text, wanted or text, False)
    if capture:
        s.snapshot(capture)
    s.key("enter")
    assert menu(s, "Commands")["ticket"] == before["ticket"]
    s.button("menu.item." + before["selected"])
    assert menu(s, "Commands")["reason"] == before["reason"]
    s.key("escape")
    closed(s)


def explorer(opts):
    with workspace("Chooser.typ", PAPER, opts, {"notes.txt": "one"}, PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        m = search(s, "")
        # An unavailable suffix must not strand End on the first entry.
        for stroke, dest in (("end", -1), ("pagedown", -1), ("down", 0), ("up", -1),
                             ("home", 0), ("pageup", 0)):
            s.key(stroke)
            after = menu(s, "Commands")
            assert after["selected"] == m["enabled"][dest] and not after["reason"], (stroke, after["selected"])
        ids = set(m["results"])
        assert len([i for i in ids if i.startswith("tex_refactor.")]) == 12
        assert len([i for i in ids if i.startswith("tex_autofix.")]) == 21
        assert len([i for i in ids if i.startswith("editor.convert_math.")]) == 8
        s.key("escape")
        links, _ = targets()
        found = set(search(s, "settings.")["results"])
        assert {"settings." + key for key, _, _ in links} <= found
        s.key("escape")
        denied(s, "Copy selected relative path", "workspace.copy_selection_relative_path",
               "palette-disabled" if opts.capture else "")
        denied(s, "edit.undo")
        choose_file(s, "notes.txt")
        s.key("escape")
        path = s.path.parent / "notes.txt"
        for choice, expected in [("name", path.name), ("relative_path", path.name), ("path", str(path))]:
            act(s, "workspace.copy_selection_" + choice)
            copied = s.post("clipboard")["clipboard"]
            assert (Path(copied).resolve() == path if choice == "path" else copied == expected), copied
            assert s.source() == PAPER
        denied(s, "workspace.use_selection_for_preview")
        # Replace the row's file between menu preparation and a duplicate.
        search(s, "workspace.duplicate_selection", "workspace.duplicate_selection")
        path.rename(path.with_suffix(".old"))
        path.write_text("two")
        s.key("enter")
        closed(s)
        assert not (path.parent / "notes copy.txt").exists() and path.read_text() == "two"
        assert "selection changed" in s.post("state")["chrome"]["status"]
        choose_file(s, "notes.txt")
        s.key("escape")
        act(s, "Duplicate selected workspace entry", "workspace.duplicate_selection")
        wait_for("duplicate", lambda: s.focused("notes copy.txt"))
        assert s.source() == "two"
        s.key("cmd+w")
        assert s.source() == PAPER
        denied(s, "workspace.rename_selection")
        for term, key, section in [
                ("Show document labels", "labels", "tags"), ("Show document labels", "labels", "tags"),
                ("Table of contents toc headings", "outline", "contents"), ("Show document outline", "outline", "contents"),
                ("workspace.show_subfiles", "subfiles", "subfiles"), ("workspace.show_symbols", "symbols", "symbols"),
                ("workspace.show_packages", "packages", "packages"), ("workspace.show_references", "references", "references"),
                ("workspace.show_files", "files", "files")]:
            act(s, term, "workspace.show_" + key)
            assert order(s) == [section], (section, order(s))
        if opts.capture:
            search(s, "workspace.show")
            s.snapshot("palette-explorer")
            s.key("escape")
        act(s, "label number hints", "settings.tex_number_hints")
        landed(s, "tex_number_hints", "tex_number_hint_placement")
        s.key("cmd+w")
        act(s, "Help & Tips", "application.help")
        assert s.focused("Settings") and s.post("settings")["group"] == "Help & Tips"
        assert s.post("settings")["focus"] == "settings.search"
        s.key("cmd+w")
        assert s.source() == PAPER
        print("PASS Explorer aliases, repeated section selection, stale file replacement, clipboard, recovery, Settings destinations", flush=True)


def viewers(opts):
    with workspace("PaletteView.typ", PAPER, opts, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        search(s, "Compile PDF", "build.compile")
        s.key("escape")
        s.trigger("build.toggle_automatic_compilation")
        assert s.post("state")["chrome"]["mark"] == "Paused"
        act(s, "Refresh preview only", "build.refresh_preview")

        def ready():
            state = s.post("state")
            return state["chrome"]["mark"] == "Current" and state["documentPreview"]["painted"]

        wait_for("one-off palette render", ready, 20)
        assert s.post("state")["chrome"]["paused"] and not s.path.with_suffix(".pdf").exists()
        s.trigger("build.toggle_automatic_compilation")
        print("PASS Compile PDF alias, manual palette refresh retains pause and leaves no PDF", flush=True)
        denied(s, "preview.restore")
        act(s, "preview.controls")
        assert "preview.minimize" in s.controls()
        s.button("preview.minimize")
        for _ in range(2):
            act(s, "preview.detach")
            wait_for("detached", lambda: s.post("state")["detached"])
            denied(s, "preview.detach")
            act(s, "preview.restore")
            wait_for("embedded", lambda: not s.post("state")["detached"])
        for pane in ("activity", "problems"):
            act(s, "panel." + pane)
            assert s.post("state")["pane"] == pane.title()
        s.key("cmd+5")
        start(s, opts)
        act(s, "Find", "edit.find")
        s.post("text", "palette-terminal-search")
        assert terminal(s)["query"] == "palette-terminal-search" and s.source() == PAPER
        s.key("escape")
        print("PASS palette panels, preview controls, detach and restore twice, Find handoff to terminal", flush=True)


def source(opts):
    src = r"""\documentclass{article}
\begin{document}
See \ref{a}, and \ref{b}. Wait... $x + (y+1)$.
\end{document}
"""
    config = {**PROFILE, "interface_theme": "Dark", "tex": {"build_enabled": False, "formatter": "disabled"},
              "auto_save": False, "autofix": {"enabled": ["reference-ties", "text-ellipses"]}}
    with workspace("Direct.tex", src, opts, profile=config) as s:
        s.select(src.index("y+1") + 1)
        denied(s, "tex_autofix.citation-ties")
        denied(s, "editor.convert_math.inline")
        if opts.capture:
            search(s, "tex_autofix.")
            s.snapshot("palette-rules")
            s.key("escape")
        act(s, "Convert brackets", "tex_refactor.brackets")
        assert menu(s, "Convert brackets")["count"] == 5
        s.button("menu.item.auto")
        assert s.source() == src.replace("(y+1)", r"\left(y+1\right)")
        s.key("cmd+z")
        assert s.source() == src
        s.select(src.index("y+1") + 1)
        act(s, "editor.convert_math.align_star")
        assert r"\begin{align*}" in s.source()
        s.key("cmd+z")
        assert s.source() == src
        act(s, "tex_autofix.reference-ties")
        result = s.post("wait", "autofix", 10000)["autofix"]
        assert result["fixes"] == 2 and s.source() == src.replace(r" \ref", r"~\ref"), result
        act(s, "Review changes on disk", "workspace.review_disk_changes")
        assert "split.compare" in s.controls() and s.path.read_text() == src
        s.key("escape")
        s.key("cmd+z")
        assert s.source() == src == s.path.read_text()
        print("PASS direct formula, nested bracket sizes, disabled rule, exactly one autofix family, disk comparison and undo", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    explorer(options)
    viewers(options)
    source(options)
