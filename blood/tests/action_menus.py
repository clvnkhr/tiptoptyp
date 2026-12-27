"""Exercise action lists, stale releases and native focus transitions."""
import argparse

from document import configure, workspace, wait_for
from menus import menu, closed, point


def quick_fix(opts):
    tex = "\\documentclass{article}\n\\begin{document}\nBefore \\((x)\\) and \\ref{eq:a}.\n\\end{document}\n"
    with workspace("Actions.tex", tex, opts, files={"Other.tex": tex},
                   profile={"tex": {"formatter": "disabled"}, "auto_save": False}) as s:
        s.renderer("PDFium")
        s.post("open", str(s.path.with_name("Other.tex")))
        wait_for("second tab", lambda: s.focused("Other.tex"))
        at = tex.index("x)")
        s.select(at)
        tickets = set()

        def choices(title):
            wait_for(title, lambda: s.menu_open(title))
            drop = menu(s, title)
            assert drop["ticket"] and drop["ticket"] not in tickets, drop
            tickets.add(drop["ticket"])
            return drop

        for cycle in range(3):
            s.key("cmd+period")
            parent = choices("TeX Quick Fix")
            if cycle == 0 and opts.capture:
                s.snapshot("Quick Fix and shortcuts")
            s.key("0")
            choices("Convert math")
            s.key("escape")
            choices("TeX Quick Fix")
            s.post("text", "g")
            choices("Convert brackets")
            if cycle == 0 and opts.capture:
                s.snapshot("Bracket list")
            which = "menu.item." + s.post("menu")["menu"]["selected"]
            row = s.controls()[which]
            point(s, which, "down")
            if cycle == 0:
                s.post("window", "deactivate")
                s.post("window", "activate")
            elif cycle == 1:
                s.key("ctrl+shift+tab")
                wait_for("previous tab", lambda: s.focused("Actions.tex"))
                assert s.post("state")["owner"] != parent["owner"]
            else:
                s.post("resize", 950, 620)
            closed(s)
            s.post("pointer", "up", row["x"], row["y"])
            closed(s)
            assert s.source() == tex
            if cycle == 1:
                s.key("ctrl+tab")
                wait_for("second tab", lambda: s.focused("Other.tex"))
            assert s.post("state")["owner"] == parent["owner"]
            assert s.post("wait", "autofix", 8000)["autofix"]["state"] == "cancelled"
            assert s.selection() == [at, 0] and s.source() == tex
        s.key("cmd+period")
        choices("TeX Quick Fix")
        s.key("0")
        choices("Convert math")
        s.key("1")
        assert s.source() == tex.replace(r"\((x)\)", r"\[(x)\]")
        s.key("cmd+z")
        assert s.source() == tex and s.path.read_text() == tex
        print("PASS 14 distinct menu tickets, three stale releases, app and tab changes, resize, Back, text, edit, undo", flush=True)


def documents(opts):
    profile = {"auto_save": False,
               "snippets": [{"prefix": "zcustom", "language": "typst", "description": "Custom snippet", "body": "INSERT"}],
               "templates": [{"name": "Small", "language": "typst", "source": "= Demo"}]}
    source = "= Here\n\nHello\n"
    with workspace("Choices.typ", source, opts, profile=profile, files={"old.txt": b"caf\xe9"}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(source.index("Hello"))
        initial = s.post("state")
        for action, title in (("editor.insert_snippet", "Insert snippet"), ("file.new_from_template", "New from template"),
                              ("file.recent", "Local workspaces"), ("encoding", "Import as an unsaved copy")):
            if action == "encoding":
                s.post("open", str(s.path.with_name("old.txt")))
            else:
                s.trigger(action)
            menu(s, title)
            if opts.capture:
                s.snapshot(title)
            s.post("window", "deactivate")
            s.post("window", "activate")
            closed(s)
            assert s.source() == source and s.post("state")["owner"] == initial["owner"]
        s.trigger("editor.insert_snippet")
        s.post("text", "zcustom")
        s.key("enter")
        assert s.source() == source.replace("Hello", "INSERTHello"), s.source()
        s.key("cmd+z")
        assert s.source() == source
        s.trigger("file.new_from_template")
        s.key("enter")
        assert s.source() == "= Demo"
        s.replace("")
        s.key("cmd+w")
        wait_for("back", lambda: s.focused(s.path.name))
        s.post("open", str(s.path.with_name("old.txt")))
        s.key("enter")
        assert s.focused("Import old.txt")
        s.button("Import copy")
        assert s.source() == "café"
        s.replace("")
        s.key("cmd+w")
        wait_for("unchanged document", lambda: s.focused(s.path.name))
        assert s.source() == source and s.path.with_name("old.txt").read_bytes() == b"caf\xe9"
        print("PASS cancelled and completed snippet, template, workspace and encoding menus without changing originals", flush=True)


def form(opts):
    sites = ["https://www.overleaf.com/project/" + key * 24 for key in ("a", "b")]
    profile = {"overleaf_projects": sites, "overleaf_storage": {sites[1]: {"directory": "/tmp/example", "keep_local_copy": True}}}
    with workspace("Draft.typ", "= Draft\n", opts, profile=profile) as s:
        s.trigger("file.overleaf")
        s.post("text", "draft")
        previous = s.post("overleaf")
        s.button("overleaf.recent")
        assert s.menu_open("Recent Overleaf projects") and s.focused("Overleaf")
        assert len(s.post("windows")["windows"]) == 2
        s.key("down")
        s.key("escape")
        assert s.post("overleaf") == previous
        s.button("overleaf.recent")
        s.key("down")
        s.key("enter")
        saved = s.post("overleaf")["overleaf"]
        assert saved["url"] == sites[1] and saved["directory"] == "/tmp/example" and saved["keep"]
        s.key("escape")
        assert s.source() == "= Draft\n"
        print("PASS Overleaf Recent stays in its form, preserves draft on cancel, selects saved directory, never connects", flush=True)


if __name__ == "__main__":
    config = configure(argparse.ArgumentParser())
    quick_fix(config)
    documents(config)
    form(config)
