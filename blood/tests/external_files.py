"""External document actions through hidden Blood windows, without Finder automation."""
import argparse
from pathlib import Path

from document import configure, wait_for, workspace


PROFILE = {"auto_save": False, "ltex": {"enabled": False}}


def finder(opts):
    with workspace("Original.typ", "= Notes\n", opts, files={"Other 章.typ": "Second.\n", "Third.txt": "Third.\n"},
                   profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        second = str(s.path.with_name("Other 章.typ"))
        third = str(s.path.with_name("Third.txt"))
        try:
            s.post("finder", "Third.txt")
        except RuntimeError as error:
            assert "absolute" in str(error), error
        else:
            raise AssertionError("Accepted a relative path")
        s.post("finder", third + ".absent")
        assert len(s.post("windows")["windows"]) == 1
        s.replace("My unsaved draft.")
        s.post("finder", second, third, second)
        wait_for("second external window", lambda: s.focused("Third.txt"))
        assert len(s.post("windows")["windows"]) == 3
        assert s.source() == "Third.\n"
        s.key("cmd+shift+w")
        wait_for("first external window", lambda: s.focused("Other 章.typ"))
        assert s.source() == "Second.\n"
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        if opts.capture:
            s.snapshot("finder")
        s.key("cmd+shift+w")
        wait_for("return to original window", lambda: s.focused(s.path.name))
        assert s.source() == "My unsaved draft."
        s.restore()
        s.trigger("file.new_window")
        wait_for("blank editor", lambda: len(s.post("windows")["windows"]) == 2 and not s.post("state")["chrome"]["tabs"])
        s.post("finder", third)
        wait_for("separate document", lambda: s.focused("Third.txt"))
        assert len(s.post("windows")["windows"]) == 3
        s.key("cmd+shift+w")
        wait_for("return to blank editor", lambda: len(s.post("windows")["windows"]) == 2)
        s.key("cmd+shift+w")
        wait_for("original after blank editor", lambda: s.focused(s.path.name))
        s.trigger("file.new_window")
        wait_for("last empty window", lambda: len(s.post("windows")["windows"]) == 2)
        current = s.post("state")["id"]
        s.post("window", "activate", 1)
        s.key("cmd+shift+w")
        wait_for("single blank window", lambda: s.post("state")["id"] == current)
        s.post("finder", second)
        wait_for("reused window", lambda: s.focused("Other 章.typ"))
        assert len(s.post("windows")["windows"]) == 1 and s.post("state")["id"] == current
        assert s.source() == "Second.\n"
        s.post("finder", str(s.path.parent))
        wait_for("folder workspace", lambda: len(s.post("windows")["windows"]) == 2)
        assert Path(s.post("state")["chrome"]["root"]).samefile(s.path.parent)
        print("PASS external files, missing path, duplicate suppression, separate windows and intact draft", flush=True)


def drops(opts):
    import os
    from tempfile import TemporaryDirectory
    from explorer import target

    with TemporaryDirectory(prefix="outside ttt ") as source, workspace(
            "Drops.typ", "= Main document\n\nUntouched.\n", opts, profile=PROFILE,
            files={"drafts/keep.txt": "Original.\n", "Intro.typ": "= Another page\n"}) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        source = Path(source).resolve()
        files = s.path.parent
        drafts = files / "drafts"
        text = source / "章 one.txt"
        text.write_text("Second tab.\n")
        typ = source / "Report.typ"
        typ.write_text("= Report\n\nExternal file.\n")
        png = source / "graphic.bin"
        png.write_bytes(bytes(range(256)) * 1300)
        link = source / "ignored.txt"
        link.symlink_to(text)
        pipe = source / "pipe"
        os.mkfifo(pipe)
        clash = source / "keep.txt"
        clash.write_text("Do not replace.\n")
        outside = source / "outside"
        outside.mkdir()
        (drafts / "redirect").symlink_to(outside, target_is_directory=True)
        (drafts / "to-source").symlink_to(typ)
        attack = source / "to-source"
        attack.write_text("No.\n")
        def drop(x, y, *paths):
            return s.post("drop-files", x, y, *map(str, paths))["accepted"]

        def idle():
            wait_for("import receipt", lambda: s.post("imports")["importing"] == 0)

        assert not s.post("drag-files", 1002, 300)["accepted"]
        assert not drop(1002, 300, text)
        assert s.post("drag-files", 355, 360)["accepted"]
        if opts.capture:
            s.snapshot("open-files")
        s.post("drag-files", "cancel")
        assert len(s.post("state")["chrome"]["tabs"]) == 1
        s.post("context", 340, 132)
        assert not drop(355, 360, text)
        s.key("escape")
        assert s.source() == s.path.read_text()
        assert drop(380, 360, text, typ, text, link, pipe)
        wait_for("external tabs", lambda: s.focused("Report.typ"))
        assert len(s.post("state")["chrome"]["tabs"]) == 3
        assert s.source() == typ.read_text()
        assert not (files / text.name).exists()
        assert drop(380, 360, text)
        assert s.source() == text.read_text() and len(s.post("state")["chrome"]["tabs"]) == 3
        s.key("cmd+w")
        s.key("cmd+w")
        wait_for("original", lambda: s.focused("Drops.typ"))
        assert s.source() == s.path.read_text()
        print("PASS opening dropped files in tabs, duplicate reuse, no link or FIFO reads, preview and menu rejection", flush=True)

        def folder(name):
            wait_for("file target", lambda: target(s, name))
            item = target(s, name)
            return item["x"], item["y"]

        xy = folder("drafts")
        assert s.post("drag-files", *xy)["accepted"]
        if opts.capture:
            s.snapshot("folder-files")
        assert drop(*xy, png, text, clash, link, pipe, attack, outside)
        idle()
        assert (drafts / png.name).read_bytes() == png.read_bytes()
        assert (drafts / text.name).read_bytes() == text.read_bytes()
        assert (drafts / clash.name).read_text() == "Original.\n"
        assert typ.read_text().endswith("External file.\n") and (drafts / "to-source").is_symlink()
        assert not any((drafts / p.name).exists() for p in [link, pipe, outside])
        assert not any(drafts.glob(".tiptoptyp-*"))
        assert drop(*folder(""), typ)
        idle()
        assert (files / typ.name).read_bytes() == typ.read_bytes()
        wait_for("updated file list", lambda: target(s, typ.name))
        assert s.source() == s.path.read_text()
        print("PASS folder and root imports, Unicode, binary bytes, collisions, source and destination links, FIFO, automatic tree refresh", flush=True)

        legacy = source / "Old.txt"
        legacy.write_bytes(b"caf\xe9")
        assert drop(353, 136, legacy, typ)
        wait_for("decode menu", lambda: s.menu_open("Import legacy text"))
        s.key("escape")
        assert len(s.post("state")["chrome"]["tabs"]) == 1
        assert drop(353, 136, legacy, typ)
        wait_for("decode menu reopened", lambda: s.menu_open("Import legacy text"))
        s.button("Windows-1252")
        s.button("Open converted copy")
        wait_for("rest of file batch", lambda: s.focused("Report.typ"))
        assert s.source() == typ.read_text()
        s.key("cmd+w")
        assert s.source() == "café" and legacy.read_bytes() == b"caf\xe9"
        s.replace("")
        s.key("cmd+w")
        assert s.source() == s.path.read_text()
        print("PASS mixed encodings, dismissed batch, accepted conversion, next item and intact original", flush=True)

        from save_io import hold
        blocked = source / "blocked.txt"
        blocked.write_text("Wait for permission.\n")
        spare = source / "fresh.txt"
        spare.write_text("Copied once.")
        with hold(blocked, writing=True):
            assert drop(*folder("drafts"), blocked)
            wait_for("active import", lambda: s.post("imports")["importing"] > 0)
            ticket = s.post("imports")["importing"]
            assert drop(*folder("drafts"), spare)
            assert s.post("imports")["importing"] == ticket and not (drafts / spare.name).exists()
            s.select(0)
            s.post("text", "Fresh. ")
            assert s.source().startswith("Fresh. ")
            s.key("escape")
            idle()
            assert not (drafts / blocked.name).exists()
            assert drop(*folder("drafts"), spare)
            idle()
            assert (drafts / spare.name).read_text() == spare.read_text()
        s.restore()
        with hold(blocked, writing=True):
            assert drop(*folder("drafts"), blocked)
            wait_for("second active import", lambda: s.post("imports")["importing"])
            drafts.rename(files / "old")
            drafts.mkdir()
        idle()
        for directory in [drafts, files / "old"]:
            assert not (directory / blocked.name).exists() and not list(directory.glob(".tiptoptyp-*"))
        with hold(blocked, writing=True):
            assert drop(*folder("drafts"), blocked)
            wait_for("third active import", lambda: s.post("imports")["importing"])
            s.post("open", str(outside))
            wait_for("workspace departure", lambda: Path(s.post("state")["chrome"]["root"]).samefile(outside))
            idle()
        assert not (drafts / blocked.name).exists() and not list(drafts.glob(".tiptoptyp-*"))
        print("PASS paused import, no queued second drop, continued editing, cancellation, retry, folder replacement and workspace departure", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    finder(options)
    drops(options)
