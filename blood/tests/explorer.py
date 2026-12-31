"""Drive Explorer paths via real control-click, screen coordinates and keyboard."""
import argparse
from document import workspace, wait_for, configure


def target(s, name):
    controls = s.post("controls")["controls"]
    if not name:
        return next(h for h in controls if h["name"] == "shelf.0")
    return next((h for h in controls
                 if h["name"] == "explore" and h["hint"].strip().lstrip("▾▸ ").strip() == name), None)


def menu(s, name, action=None):
    wait_for("Explorer entry " + name, lambda: target(s, name))
    item = target(s, name)
    s.post("context", item["x"], item["y"])
    assert s.menu_open("File actions") and s.post("menu")["menu"]["bounds"][1] >= 32
    assert "context.tree.new" in s.controls()
    if action:
        s.button("context.tree." + action)


def name_item(s, title, name):
    if title in {'New folder', 'New document', 'Rename', 'Duplicate file', 'Rename file'}:
        wait_for(title, lambda: s.menu_open(title))
        assert not s.post('state')['modal']
    else:
        wait_for(title, lambda: s.focused(title))
    s.key("cmd+a")
    s.post("text", str(name))
    s.key("enter")


def local(opts):
    with workspace("main.typ", "= Start\n", opts, {"readme.txt": "unchanged\n"},
                   profile={"ltex": {"enabled": False}}) as s:
        files = s.path.parent
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        menu(s, "")
        assert "context.tree.trash" not in s.controls()
        s.key("escape")
        menu(s, "main.typ")
        assert "context.tree.pin" in s.controls()
        if opts.capture:
            s.snapshot("File actions")
        s.button("context.tree.pin")
        wait_for("pinned main", lambda: s.post("state")["chrome"]["tabs"][0]["pinned"])
        menu(s, "readme.txt", "copy_path")
        assert s.post("clipboard")["clipboard"].endswith("/readme.txt")
        menu(s, "readme.txt", "duplicate")
        wait_for("duplicate", lambda: s.focused("readme copy.txt"))
        menu(s, "readme copy.txt", "rename")
        name_item(s, "Rename", "chapter.txt")
        wait_for("rename", lambda: s.focused("chapter.txt"))
        assert (files / "chapter.txt").read_text() == "unchanged\n"
        menu(s, "", "folder")
        name_item(s, "New folder", "drafts")
        menu(s, "drafts", "new")
        name_item(s, "New document", "notes.txt")
        wait_for("nested document", lambda: s.focused("notes.txt"))
        assert (files / "drafts/notes.txt").is_file()
        menu(s, "chapter.txt", "move")
        name_item(s, "Choose folder", files / "drafts")
        wait_for("moved chapter", lambda: (files / "drafts/chapter.txt").exists())
        for command, expected in [("copy_name", "chapter.txt"), ("copy_relative", "drafts/chapter.txt")]:
            menu(s, "chapter.txt", command)
            assert s.post("clipboard")["clipboard"] == expected
        menu(s, "chapter.txt", "trash")
        wait_for("trash confirmation", lambda: s.focused("to Trash"))
        s.button("Cancel")
        assert (files / "drafts/chapter.txt").read_text() == (files / "readme.txt").read_text()
        menu(s, "chapter.txt", "window")
        wait_for("new window", lambda: s.focused("chapter.txt") and s.focused("notes.txt", visible_only=True))
        assert s.source() == "unchanged\n"
        assert len(s.post("windows")["windows"]) == 2
        s.key("cmd+shift+w")
        wait_for("original window", lambda: s.focused("notes.txt"))
        print("PASS local context menus, preview pin, private copy name and paths, duplicate, rename, new folder, nested file, move, trash cancellation and open in a new window", flush=True)


if __name__ == "__main__":
    local(configure(argparse.ArgumentParser()))
