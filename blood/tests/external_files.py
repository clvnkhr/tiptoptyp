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


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    finder(options)
