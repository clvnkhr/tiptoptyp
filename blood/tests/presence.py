"""Collaborator seek and follow against an isolated frontend, including outbound cursor updates."""
import argparse
import time
from document import configure, workspace, wait_for
from overleaf import PREFS, StorageFixture, connect, phase
from overleaf_storage_fixture import DOCUMENT, SECOND_DOCUMENT, SOURCE, SECOND_SOURCE


class Tracking(StorageFixture):
    def javascript(self):
        return super().javascript().replace("const callback = args.at(-1);", """
    if (event === "clientTracking.updatePosition") {
      const {doc_id, row, column} = args[0]
      fetch('/fixture/browser-input?text=' + doc_id + '-' + row + '-' + column)
    }
    const callback = args.at(-1);
""")


def follow(s):
    return s.post("overleaf")["following"]


def click(s, count):
    # Separate clicks from any preceding double-click.
    time.sleep(0.49)
    item = next(h for h in s.post("controls")["controls"]
                if h["name"] == "explore" and "Fixture Collaborator" in h["hint"])
    for _ in range(count):
        s.post("click", item["x"], item["y"])


def visible(s, name, caret):
    def painted():
        if not s.focused(name):
            return False
        marks = s.post("editor")["collaborators"]
        return len(marks) == 1 and marks[0]["at"] == caret and marks[0]["name"] == "Fixture Collaborator"

    try:
        wait_for(f"{name} caret {caret}", painted)
    except AssertionError:
        print(s.post("overleaf"), s.post("editor"), s.post("state")["window"])
        raise


def other(row, column):
    return len("".join(SECOND_SOURCE.splitlines(True)[:row]).encode("utf-16-le")) // 2 + column


def exercise(opts):
    with Tracking(presence=True, preview_source="= Shared preview\nHello\n") as fixture:
        fixture.release_assets.set()
        with workspace("presence.txt", "Home\n", opts, profile=PREFS) as s:
            root = s.path.parent / "work"
            connect(s, fixture, root)
            s.post("open", str(root / "preview.typ"))
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.trigger("tabs.use_for_preview")
            pin = s.post("state")["owner"]
            s.post("open", str(root / "main.txt"))
            s.select(9, 4)
            wait_for("outbound cursor", lambda: "/fixture/browser-input?text=" + DOCUMENT + "-0-13" in fixture.requests)
            fixture.move_peer(DOCUMENT, 0, 3)
            visible(s, "main.txt", 3)
            assert s.selection() == [9, 4]
            click(s, 1)
            wait_for("single click took caret", lambda: s.selection() == [3, 0])
            assert not follow(s)
            s.select(9, 4)
            fixture.move_peer(SECOND_DOCUMENT, 145, 4)
            wait_for("peer changed files", lambda: not s.post("editor")["collaborators"])
            assert s.focused("main.txt")
            click(s, 1)
            visible(s, "other.txt", other(145, 4))
            assert not follow(s)
            s.select(4, 3)
            fixture.move_peer(SECOND_DOCUMENT, 149, 5)
            click(s, 2)
            visible(s, "other.txt", other(149, 5))
            assert follow(s) and s.selection() == [4, 3]
            s.key("cmd+s")
            assert s.selection() == [4, 3] and follow(s)
            before_follow = [q for q in fixture.requests if q.startswith("/fixture/browser-input?")]
            fixture.move_peer(DOCUMENT, 0, 8)
            visible(s, "main.txt", 8)
            assert follow(s) and s.selection() == [9, 4]
            fixture.move_peer(SECOND_DOCUMENT, 139, 2)
            visible(s, "other.txt", other(139, 2))
            assert follow(s) and s.selection() == [4, 3]
            assert s.post("state")["chrome"]["preview_owner"] == pin
            if opts.capture:
                s.snapshot("Following collaborator")
            assert [q for q in fixture.requests if q.startswith("/fixture/browser-input?")] == before_follow
            s.key("right")
            assert not follow(s)
            click(s, 2)
            assert follow(s)
            click(s, 2)
            assert follow(s)
            click(s, 3)
            assert not follow(s)
            click(s, 2)
            assert follow(s)
            fixture.remove_peer()
            wait_for("peer departure", lambda: not s.post("overleaf")["peers"])
            assert not follow(s) and not s.post("editor")["collaborators"]
            assert s.source() == SECOND_SOURCE and fixture.source == SOURCE
            fixture.move_peer(DOCUMENT, 0, 14)
            wait_for("collaborator returned", lambda: s.post("overleaf")["peers"])
            click(s, 1)
            s.select(7)
            time.sleep(0.55)
            assert s.focused("other.txt") and s.selection() == [7, 0]
            fixture.remove_peer()
            assert (root / "other.txt").read_text() == SECOND_SOURCE and (root / "main.txt").read_text() == SOURCE
            assert s.post("state")["chrome"]["preview_owner"] == pin
            phase(s, "Connected", 0)
            print("PASS outbound cursor, visible seek, repeated follow and stop, cross-document selections, Save, local motion, departure and pinned preview")


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
