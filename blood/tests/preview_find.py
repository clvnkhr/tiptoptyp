"""Preview Find in the offscreen editor, a detached viewer, and a simultaneous PDF tab."""
import argparse
from pathlib import Path
import time
from document import configure, workspace, wait_for

PAPER = ("= First\n\nNeedle in café.\n#pagebreak()\n= Second\n\n"
         "needle in the haystack.\n#pagebreak()\n= Third\n\nLast needle.\n")
PROFILE = {"ltex": {"enabled": False}}


def report(s, detached=False):
    return (s.post("preview-window", "state") if detached else s.post("state"))["preview"]


def matches(s, query, count, detached=False):
    def ready():
        state = report(s, detached)["search"]
        if state["failed"]:
            raise AssertionError(state)
        return not state["pending"] and state["query"] == query and state["count"] == count
    wait_for(f"preview reports {count} results for {query}", ready)
    return report(s, detached)["search"]


def page(s, n, detached=False):
    wait_for(f"page {n}", lambda: (p := report(s, detached))["page"] == n and p["painted"])


def pixels(s, before):
    p = report(s)
    assert p["painted"] and all(p[k] == before[k] for k in ("page", "zoom", "requests", "admissions")), (before, p)


def move(s, detached=False):
    def send(*a):
        return s.post(*(("preview-window", *a) if detached else a))

    def handle():
        return next(c for c in send("controls")["controls"] if c["name"] == "preview.drag")

    h = handle()
    x, y = h["x"], h["y"]
    dx, dy = -67, 132
    send("pointer", "down", x, y)
    send("pointer", "move", x - 19, y + 33)
    start = time.monotonic()
    for _ in range(10):
        send("pointer", "move", x + dx, y + dy)
        moved = handle()
        assert abs(moved["x"] - x - dx) < 1 and abs(moved["y"] - y - dy) < 1, (h, moved)
        time.sleep(0.044)
    send("pointer", "up", x + dx, y + dy)
    assert time.monotonic() - start >= 0.4 and handle() == moved


def search(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with workspace("preview-find.typ", PAPER, opts, profile=PROFILE) as s:
        s.renderer(renderer)
        s.select(2, 5)
        original = s.selection()
        s.post("focus", "preview")
        s.key("backspace")
        s.key("left")
        before = report(s)
        s.key("cmd+f")
        assert s.post("state")["pane"] == "preview.query" and "find.query" not in s.controls()
        for text in ("preview typing t " + renderer, "another query " + renderer, "café"):
            s.key("cmd+f")
            s.key("cmd+a")
            s.post("text", text)
            matches(s, text, int(text == "café"))
            pixels(s, before)
        s.key("cmd+a")
        s.key("delete")
        matches(s, "", 0)
        pixels(s, before)
        s.post("text", "needle")
        assert matches(s, "needle", 3)["selected"] == 1
        s.button("preview.case")
        assert matches(s, "needle", 2)["sensitive"]
        s.button("preview.case")
        matches(s, "needle", 3)
        s.button("preview.outline")
        wait_for("three outline entries", lambda: report(s)["search"]["outline"] == 3)
        pixels(s, before)
        if opts.capture:
            s.snapshot("preview-find")
        move(s)
        pixels(s, before)
        assert s.selection() == original and s.source() == PAPER
        print("PASS focused search, replacement, clear, case, Unicode, outline, 10 stationary frames, no new rasters", flush=True)
        s.key("enter")
        page(s, 2)
        s.key("cmd+g")
        page(s, 3)
        s.key("cmd+shift+g")
        page(s, 2)
        s.button("preview.previous_hit")
        page(s, 1)
        s.button("preview.next_hit")
        page(s, 2)
        s.button("preview.back")
        page(s, 1)
        s.button("preview.forward")
        page(s, 2)
        s.button("preview.page")
        s.post("text", "1")
        s.key("enter")
        page(s, 1)
        s.button("preview.query")
        s.post("text", "Second")
        s.key("enter")
        page(s, 2)
        s.key("cmd+a")
        s.post("text", "Third")
        s.key("enter")
        s.key("cmd+a")
        s.post("text", "absent")
        matches(s, "absent", 0)
        page(s, 2)
        destination = next(c for c in s.post("controls")["controls"] if c["name"] == "preview.destination" and c["hint"] == "Third")
        s.post("click", destination["x"], destination["y"])
        page(s, 3)
        assert s.source() == PAPER
        print("PASS page history, numeric entry, bookmark, result traversal, queued and superseded navigation", flush=True)
        s.button("preview.popout")
        page(s, 3, True)
        def pop(*a):
            return s.post("preview-window", *a)
        pop("button", "preview.minimize")
        assert not report(s, True)["search"]["open"]
        pop("key", "cmd+f")
        assert pop("state")["window"]["responder"] == "preview.query"
        pop("key", "cmd+a")
        pop("preedit", "caf")
        pop("commit", "café")
        matches(s, "café", 1, True)
        pop("key", "enter")
        page(s, 1, True)
        move(s, True)
        if opts.capture:
            path = Path(pop("snapshot")["path"])
            assert path.read_bytes().startswith(b"\x89PNG")
            print("Capture preview-find-detached", path, flush=True)
        pop("key", "cmd+w")
        page(s, 1)
        assert not s.post("state")["detached"]
        assert s.source() == PAPER and s.selection() == original
        print("PASS hidden detached controls, focus, composition, navigation, held drag, redock, source isolation", flush=True)


def ownership(opts):
    renderer = "Tinymist" if opts.interactive else "PDFium"
    with workspace("search-owners.typ", PAPER, opts, files={"other.typ": "= Another\n\nOther text.\n"}, profile=PROFILE) as s:
        s.renderer(renderer)
        s.trigger("preview.find")
        s.post("text", "needle")
        owner = s.post("state")["chrome"]["preview_owner"]
        s.post("open", str(s.path.parent / "other.typ"))
        s.renderer(renderer)
        assert s.post("state")["chrome"]["preview_owner"] == owner
        matches(s, "needle", 3)
        s.trigger("preview.unpin")
        s.renderer(renderer)
        assert s.post("state")["chrome"]["preview_owner"] != owner
        assert report(s)["count"] == 1 and not report(s)["search"]["open"]
        s.key("cmd+w")
        s.renderer(renderer)
        s.trigger("preview.find")
        s.post("text", "needle")
        matches(s, "needle", 3)
        s.select(0)
        s.replace(PAPER.replace("Last needle", "Last change"))
        s.renderer(renderer)
        matches(s, "needle", 2)
        s.restore()
        s.renderer(renderer)
        matches(s, "needle", 3)
        s.key("cmd+r")
        assert s.post("wait", "export", 30000)["exported"]
        s.trigger("preview.popout")
        page(s, 1, True)
        s.post("open", str(s.path.with_suffix(".pdf")))
        s.renderer("PDFium")
        s.key("cmd+f")
        s.post("text", "Third")
        s.post("preview-window", "key", "cmd+f")
        s.post("preview-window", "text", "Second")
        matches(s, "Third", 1)
        matches(s, "Second", 1, True)
        s.key("enter")
        s.post("preview-window", "key", "enter")
        page(s, 3)
        page(s, 2, True)
        s.key("escape")
        assert not report(s)["search"]["open"]
        matches(s, "Second", 1, True)
        s.key("cmd+w")
        s.post("preview-window", "close")
        page(s, 2)
        assert s.source() == PAPER
    print("PASS retained query, follow-active departure, unsaved revision, restore, independent PDF tab and detached search", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    search(options)
    ownership(options)
