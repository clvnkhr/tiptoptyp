"""An existing repository, nested Files rows and the matching Git shelf."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from document import configure, opened, wait_for
from explorer import target
from shelves import drag
import tab_strip
import terminal
from window_alignment import pixels

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sample_repository import NAME, MAIN, CHAPTER, PROOF, create_example, git_environment
from preview_app import seed

PROFILE = {"auto_save": False, "floating_status_history": False, "ltex": {"enabled": False}, "english_grammar": False}


def click(s, name, event="click"):
    h = target(s, name)
    assert h, name
    s.post(event, h["x"], h["y"])


def badge(s, name):
    h = target(s, name)
    assert h, name
    return s.post("hover", h["x"] + h["width"] / 2 - 13, h["y"])["hint"]


def expand(s, name):
    y = s.controls()[name]["y"]
    h = next(item for item in s.post("controls")["controls"] if item["name"] == "shelf.pop" and item["y"] == y)
    s.post("click", h["x"], h["y"])


def check(s, opts, git):
    def report():
        state = s.post("wait", "git", 12000)["git"]
        assert state["branch"] == "main" and state["upstream"] == "origin/main" and state["ahead"] == 1, state
        assert not state["error"] and sorted(state["staged"]) == sorted(git("diff", "--cached", "--name-only").decode().splitlines())
        return state

    s.renderer("Tinymist" if opts.interactive else "PDFium")
    s.post("resize", 1300, 880)
    start = report()
    assert start["staged"] == [PROOF] and sorted(start["working"]) == [CHAPTER, "notes.md"]
    assert {"git.fetch", "git.pull", "git.push", "git.setup"} <= s.controls().keys()
    push = s.controls()["git.push"]
    assert push["hint"] == "Push 1 commit" and push["width"] > s.controls()["git.pull"]["width"]
    s.button("shelf.1")
    assert s.controls()["git.push"]["hint"] == push["hint"] and "git.pull" not in s.controls()
    if opts.capture:
        s.snapshot("Collapsed Git reminder")
    collapsed = s.controls()["git.push"]
    s.post("click", collapsed["x"], collapsed["y"])
    assert s.focused("Push main?"), (collapsed, s.post("state")["chrome"]["status"], s.post("windows"))
    s.button("Cancel")
    assert report()["ahead"] == 1
    s.button("shelf.1")
    assert target(s, "main")["y"] < target(s, PROOF)["y"] < target(s, CHAPTER)["y"]
    assert target(s, "Unstage all")["width"] < target(s, "main")["width"] / 2
    if opts.capture:
        s.snapshot("Existing repository")
    s.button("shelf.2")
    for name, child in [("chapters", "initial.typ"), ("proofs", "duality.typ"), ("figures", "kernel.svg")]:
        click(s, name)
        wait_for(child, lambda: target(s, child))
    click(s, "main.typ")
    wait_for("tree", lambda: target(s, "refs.bib"))
    assert badge(s, "chapters") == badge(s, "proofs") == "Contains Git changes"
    assert badge(s, "duality.typ") == "Staged · Added"
    assert badge(s, "initial.typ") == "Working tree · Modified"
    assert badge(s, "notes.md") == "Untracked file"
    assert not badge(s, "figures") and not badge(s, "README.md")
    if opts.capture:
        s.snapshot("Files and changes")
    expand(s, "shelf.1")
    if opts.capture:
        s.snapshot("Expanded Git")
    click(s, "main")
    assert s.menu_open("main  →  origin/main") and "menu.item.setup" in s.controls()
    menu = s.post("menu")["menu"]
    assert menu["bounds"][1] >= target(s, "main")["y"] + target(s, "main")["height"]/2
    assert menu["bounds"][0] <= 12
    if opts.capture:
        s.snapshot("Branch menu")
    s.key("escape")
    click(s, CHAPTER, "context")
    assert s.menu_open(CHAPTER) and "menu.item.stage" in s.controls()
    s.key("escape")
    assert report()["staged"] == [PROOF]
    click(s, CHAPTER)
    s.button("menu.item.stage")
    assert sorted(report()["staged"]) == [CHAPTER, PROOF]
    expand(s, "shelf.1")
    assert badge(s, "initial.typ") == "Staged · Modified"
    click(s, CHAPTER, "context")
    s.button("menu.item.unstage")
    assert report()["staged"] == [PROOF]
    assert badge(s, "initial.typ") == "Working tree · Modified"
    print("PASS existing repository, branch and change menus, index, nested folder and file marks", flush=True)

    # Preserve a manual height while the number of changes and groups changes.
    handle = s.controls()["rail.resize.0"]
    x, y = handle["x"], handle["y"]
    s.post("pointer", "down", x, y)
    s.post("pointer", "move", x, y - 36)
    s.post("pointer", "up", x, y - 36)
    shifted = s.controls()["rail.resize.0"]["y"]
    assert abs(shifted - y + 36) <= 1, (y, shifted)
    click(s, "Stage all")
    assert len(report()["staged"]) == 3
    assert abs(s.controls()["rail.resize.0"]["y"] - shifted) <= 1
    assert badge(s, "notes.md") == "Staged · Added"
    click(s, "Unstage all")
    assert not report()["staged"]
    assert badge(s, "duality.typ") == "Untracked file"
    assert abs(s.controls()["rail.resize.0"]["y"] - shifted) <= 1
    assert s.path.read_text() == MAIN and not s.path.with_suffix(".pdf").exists()
    print("PASS group hit regions, manual height and marks after stage all and unstage all", flush=True)

    expand(s, "shelf.1")
    row = target(s, CHAPTER)
    x, y = row["x"], row["y"]
    s.post("click", x, y)
    s.post("pointer", "down", x, y)
    s.post("pointer", "up", x + 260, y - 55)
    assert not s.post("comparison")["comparison"] and s.focused("main.typ")
    s.post("click", x, y)
    s.post("click", x, y)
    wait_for("direct Git comparison", lambda: s.post("comparison")["comparison"])
    assert s.focused("initial.typ") and report()["comparing"]
    if opts.capture:
        s.snapshot("Double-click comparison")
    s.button("compare.close")
    assert not s.post("comparison")["comparison"]
    print("PASS cancelled second press and direct double-click comparison", flush=True)


def open_files(s, opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    s.renderer(engine)
    s.post("resize", 1344, 928)
    for name in (CHAPTER, PROOF, "main.typ"):
        path = s.path.parent / name
        s.post("open", str(path))
        wait_for("focus", lambda: s.focused(path.name))
    s.renderer(engine)
    assert s.post("wait", "git", 12000)["git"]["staged"] == [PROOF]
    s.button("shelf.2")
    for folder, child in [("chapters", "initial.typ"), ("proofs", "duality.typ"), ("figures", "kernel.svg")]:
        if not target(s, child):
            click(s, folder)
        wait_for(child, lambda: target(s, child))
    s.trigger("tabs.use_for_preview")
    s.post("hover", 720, 580)
    main = tab_strip.chrome(s)["preview_owner"]

    def inspect(focus):
        state = tab_strip.chrome(s)
        assert state["preview_owner"] == main
        assert state["tabs"][state["active"]]["name"] == focus
        assert [tab["name"] for tab in state["tabs"] if tab["pinned"]] == ["main.typ"]
        tabs = {Path(hit["hint"]).name: hit for hit in tab_strip.hits(s)}
        rows = {name: target(s, name) for name in (*tabs, "solutions.typ")}
        assert all(rows.values()) and len(tabs) == 3
        shot = s.post("snapshot")
        if opts.capture:
            print("Capture", engine, focus, "and pinned main", shot["path"], flush=True)
        data, w, _, k = pixels(opts.binary, shot)

        def sample(x, y):
            start = 4 * (int(y * k) * w + int(x * k))
            return data[start:start+3]

        def edge(name):
            h = tabs[name]
            return sample(h["x"], h["y"] + h["height"]/2 - 1)

        # Use the actual accent from the active tab for both light and
        # dark modes. An open ring is smaller than a full-height stripe.
        accent = edge(focus)

        def ink(x, y, width, height):
            return sum(max(abs(a-b) for a, b in zip(accent, sample(x+i/k, y+j/k))) < 20
                       for i in range(round(width*k)) for j in range(round(height*k))) / k**2

        for name, h in rows.items():
            y = h["y"]
            marker = ink(1, y-7, 7, 14)
            if name == focus:
                assert marker > 28, (name, marker, accent)
            elif name in tabs:
                assert 2 < marker < 23 and edge(name) != accent, (name, marker, accent)
            else:
                assert not marker, (name, marker)
            if name == "main.typ":
                assert ink(h["x"] + h["width"]/2 - 26, y-7, 24, 14) > 18
            if name == "duality.typ":
                # The staged A has the same background as the rest of its row.
                x = h["x"] + h["width"]/2 - 14
                assert sample(x-7, y) == sample(x-14, y)
        eyes = dict(zip(tabs, tab_strip.hits(s, "pin"), strict=True))
        main_eye = eyes["main.typ"]
        assert sample(main_eye["x"]-9, main_eye["y"]-8) != sample(tabs["main.typ"]["x"], main_eye["y"]-8)

    def eye_pixels(label):
        cells = tab_strip.hits(s, "pin")
        shot = s.post("snapshot")
        if opts.capture:
            print("Capture", engine, label, shot["path"], flush=True)
        data, w, _, k = pixels(opts.binary, shot)

        def box(c):
            return b"".join(data[4*(y*w+round(k*(c["x"]-10))):4*(y*w+round(k*(c["x"]+10)))]
                            for y in range(round(k*(c["y"]-9)), round(k*(c["y"]+9))))

        return [(tab_strip.point(cell), box(cell)) for cell in cells]

    for name in ("main.typ", "initial.typ"):
        click(s, name)
        wait_for("focus", lambda: s.focused(name))
        inspect(name)
    before = eye_pixels("Inactive eyes hidden")
    s.post("window", "move", "editor", *tab_strip.point(tab_strip.hits(s)[2]))
    over = eye_pixels("Tab hover")
    assert before[:2] == over[:2] and before[2][0] == over[2][0] and before[2][1] != over[2][1]
    assert len(set(before[2][1][::4])) == 1
    s.post("window", "move", "editor", *tab_strip.point(tab_strip.hits(s, "close")[2]))
    assert eye_pixels("Hover close") == over
    s.post("window", "move", "editor", 720, 580)
    assert eye_pixels("Leave tab") == before
    assert badge(s, "duality.typ") == "Staged · Added"
    dest = tab_strip.right(s)
    tab_strip.start(s, tab_strip.hits(s)[0], dest)
    s.post("pointer", "up", *dest)
    tab_strip.rest(s)
    assert tab_strip.order(s)[-1] == "main.typ"
    inspect("initial.typ")
    print("PASS", engine, "active stripe, open rings, closed file, pinned preview, Git mark and tab reorder", flush=True)


def commit_in_shelf(base, opts, theme):
    work = base / "compose"
    shutil.copytree(base / "prefs", work / "prefs")
    env = git_environment(work)
    git = create_example(work, env)
    with opened(work / NAME / "main.typ", opts, work, extra=("--ui-theme", theme), env=env) as s:
        def hit(name):
            h = s.controls()[name]
            s.post("window", "click", "editor", h["x"], h["y"])

        def composing():
            st = s.post("state")
            assert st["pane"] == "git.message" and not st["modal"]
            assert len(s.post("windows")["windows"]) == 1 and s.source() == MAIN

        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.post("resize", 1220, 799)
        assert s.post("wait", "git", 12000)["git"]["staged"] == [PROOF]
        previous = git("rev-parse", "HEAD")
        s.post("focus", "source")
        s.post("text", "X")
        s.trigger("git.commit")
        s.post("text", "Park this draft")
        s.key("cmd+enter")
        state = s.post("state")
        assert "Save changes" in state["chrome"]["status"] and state["pane"] == "git.message"
        assert git("rev-parse", "HEAD") == previous
        s.key("escape")
        s.key("cmd+z")
        s.trigger("git.commit")
        composing()
        assert "git.submit" in s.controls()
        s.key("cmd+a")
        s.key("backspace")
        s.key("escape")
        hit("git.message")
        composing()
        s.key("cmd+enter")
        assert "git.submit" not in s.controls()
        s.post("preedit", "日本", 3)
        assert s.post("ime")["composing"]
        s.key("escape")
        assert not s.post("ime")["composing"] and "git.submit" not in s.controls()
        composing()
        subject = "Prove duality by density"
        s.post("text", subject)
        assert s.controls()["git.message"]["height"] == 24
        assert target(s, "Recent commits"), "short Contents should yield space to Git"
        first_line = s.post("ime")["y"]
        if opts.capture:
            s.snapshot("Inline Git commit")
        s.key("enter")
        assert s.controls()["git.message"]["height"] == 44
        assert s.post("ime")["y"] >= first_line + 18
        s.post("text", "discard me")
        s.key("cmd+z")
        s.post("commit", "Extend the estimates to compactly supported test functions.")
        assert s.controls()["git.message"]["height"] == 80
        s.key("escape")
        assert s.post("state")["pane"] == "source" and "git.submit" not in s.controls()
        assert previous == git("rev-parse", "HEAD")
        s.button("shelf.1")
        assert "git.message" not in s.controls()
        # A status scan must not send the next keystrokes into the document.
        s.trigger("git.refresh")
        s.trigger("git.commit")
        composing()
        s.post("text", "!")
        s.key("cmd+z")
        assert s.post("wait", "git", 12000)["git"]["staged"] == [PROOF]
        composing()
        assert "git.submit" in s.controls()
        if opts.capture:
            s.snapshot("Multiline Git commit")

        # A press on "Commit staged · 1" must not answer a changed review,
        # even when the new button occupies exactly the same screen pixels.
        button = s.controls()["git.submit"]
        assert button["hint"] == "Commit staged · 1"
        s.post("window", "down", "editor", button["x"], button["y"])
        git("add", "notes.md")
        s.trigger("git.refresh")
        updated = s.post("wait", "git", 12000)["git"]
        assert sorted(updated["staged"]) == [PROOF, "notes.md"]
        assert s.controls()["git.submit"]["hint"] == "Commit staged · 2"
        s.post("window", "up", "editor", button["x"], button["y"])
        assert s.post("wait", "git", 12000)["git"]["staged"] == updated["staged"]
        assert git("rev-parse", "HEAD") == previous
        composing()
        # Updating only the index between review and submit forces the
        # Git worker to refuse the old selection and leave the message intact.
        git("restore", "--staged", "notes.md")
        s.key("cmd+enter")
        refused = s.post("wait", "git", 12000)["git"]
        assert "Repository changed" in refused["error"], refused
        assert git("rev-parse", "HEAD") == previous
        s.trigger("git.refresh")
        assert s.post("wait", "git", 12000)["git"]["staged"] == [PROOF]
        assert s.controls()["git.submit"]["hint"] == "Commit staged · 1"
        print("PASS unsaved refusal, cancelled Git press, stale review and draft retained for retry", flush=True)
        s.post("resize", 700, 430)
        composing()
        commit = s.controls()["git.submit"]
        assert commit["height"] == 21 and commit["y"] + commit["height"] / 2 <= s.controls()["shelf.2"]["y"]
        if opts.capture:
            s.snapshot("Compact Git commit")
        s.key("cmd+enter")
        repo = s.post("wait", "git", 12000)["git"]
        assert not repo["staged"] and sorted(repo["working"]) == [CHAPTER, "notes.md"], repo
        expected = subject + "\nExtend the estimates to compactly supported test functions."
        assert git("log", "-1", "--format=%B").decode().strip() == expected
        assert git("diff", "--name-only", "HEAD^", "HEAD").decode().strip() == PROOF
        assert s.post("state")["pane"] == "source"
        s.post("resize", 1220, 799)
        hit("git.message")
        assert "git.submit" not in s.controls()
        s.post("text", "Explain the initial estimates")
        hit("git.submit")
        repo = s.post("wait", "git", 12000)["git"]
        assert not repo["staged"] and not repo["working"] and not git("status", "--porcelain")
        assert "git.message" not in s.controls()
        assert git("log", "-1", "--format=%s").decode().strip() == "Explain the initial estimates"
        print("PASS inline Git draft, IME, undo, collapse, multiline staged commit, clearing and stage-all click", flush=True)


def publication(s, opts, git):
    from pdf_output import save, receipt, edition

    engine = "Tinymist" if opts.interactive else "PDFium"
    root = s.path.parent
    chapter = root / CHAPTER
    original = chapter.read_text()
    output = root / "main.pdf"
    marks = git("status", "--porcelain")
    index = git("ls-files", "--stage")
    s.post("resize", 1300, 860)
    s.renderer(engine)
    start = s.post("wait", "git", 12000)["git"]
    assert start["staged"] == [PROOF] and CHAPTER in start["working"]
    owner = s.post("state")["owner"]
    s.trigger("tabs.use_for_preview")
    click(s, "chapters")
    wait_for("nested chapter", lambda: target(s, "initial.typ"))
    click(s, "initial.typ")
    wait_for("child tab", lambda: s.focused("initial.typ"))
    assert s.source() == original and not output.exists()
    s.button("Undo History")
    s.post("focus", "source")
    s.key("cmd+down")
    s.post("paste", "\nConsider smooth initial data.\n")
    s.post("paste", "Assume compact support.\n")
    s.key("cmd+z")
    s.post("paste", "Assume finite energy.\n")
    s.select(s.source().index("smooth"), 6)
    s.post("paste", "continuous")
    s.renderer(engine)
    page = s.post("wait", "preview", 30000)["preview"]
    assert page["owner"] == owner and page["painted"] and not output.exists()
    assert chapter.read_text() == original
    expand(s, "shelf.9")
    wait_for("edit note", lambda: "undo.note.4" in s.controls())
    h = s.controls()["undo.note.4"]
    s.post("hover", h["x"], h["y"])
    hist = s.post("history")
    assert hist["lanes"] == 2 and hist["hint"]["node"] == 4
    if opts.capture:
        s.snapshot("Manuscript history")
    s.post("hover", 450, 325)
    expand(s, "shelf.9")
    s.button("build.options")
    assert s.controls()["menu.item.build.compile"]["hint"] == "Save main.pdf"
    if opts.capture:
        s.snapshot("Manuscript preview")
    s.button("menu.item.build.compile")
    first = save(s, output, "Consider continuous initial data.")
    assert not chapter.with_suffix(".pdf").exists()
    s.renderer(engine)
    if opts.capture:
        s.button("build.options")
        s.snapshot("Manuscript saved")
        s.key("escape")
    s.post("focus", "source")
    s.key("cmd+z")
    assert "smooth" in s.source() and "continuous" not in s.source()
    receipt(s, "Stale")
    s.renderer(engine)
    assert edition(output) == first
    if opts.capture:
        s.button("build.options")
        s.snapshot("Manuscript changed")
        s.key("escape")
    s.key("cmd+r")
    second = save(s, output, "Consider smooth initial data.")
    assert edition(output) == second and first[0] != second[0]
    assert git("status", "--porcelain") == marks and chapter.read_text() == original
    assert git("ls-files", "--stage") == index and s.path.read_text() == MAIN
    assert not chapter.with_suffix(".pdf").exists()
    s.post("focus", "source")
    s.key("cmd+z")
    s.key("cmd+z")
    assert s.source() == original
    print("PASS", engine, "nested Git file, branched undo, pinned PDF, stale after undo and fresh publication with untouched index", flush=True)


def folder(s, opts, git):
    s.post("resize", 1260, 790)
    state = s.post("wait", "git", 12000)["git"]
    assert state["branch"] == "main" and state["upstream"] == "origin/main"
    assert not any(state[k] for k in ["staged", "working", "ahead", "behind", "error"]), state
    assert not s.post("state")["chrome"]["tabs"]
    push = s.controls()["git.push"]
    assert push["hint"] == "Push" and push["width"] == s.controls()["git.pull"]["width"]
    assert target(s, "Working tree clean") and target(s, "Recent commits")
    assert not target(s, ".git") and "shelf.2" not in s.controls()
    assert s.controls()["workspace.main"]["hint"] == "Open main.typ"
    for name, child in [("chapters", "initial.typ"), ("proofs", "duality.typ"), ("figures", "kernel.svg")]:
        click(s, name)
        wait_for(child, lambda: target(s, child))
    assert not badge(s, "chapters") and not badge(s, "duality.typ")
    if opts.capture:
        s.snapshot("Clean repository folder")
    start = s.controls()["rail.resize.0"]
    drag(s, start, dict(start, y=start["y"] - 70))
    shifted = s.controls()["rail.resize.0"]["y"]
    assert abs(shifted - start["y"] + 70) <= 1
    for _ in range(2):
        s.button("workspace.main")
        wait_for("main document", lambda: s.focused("main.typ"))
        assert s.source() == MAIN and "shelf.2" in s.controls()
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        assert abs(s.controls()["rail.resize.0"]["y"] - shifted) > 10
        s.trigger("file.close_tab")
        wait_for("return to project", lambda: "workspace.main" in s.controls())
        assert "shelf.2" not in s.controls() and abs(s.controls()["rail.resize.0"]["y"] - shifted) <= 1
        chrome = s.post("state")["chrome"]
        assert chrome["caption"] == "Workspace · Heat equation" and chrome["mark"] == "Folder" and not chrome["compiling"]
    assert not git("status", "--porcelain")
    print("PASS clean tracked folder, nested Files, Git history and independent document dividers", flush=True)

    s.post("resize", 640, 400)
    actions = [s.controls()[k] for k in ("workspace.main", "file.open", "file.new", "file.new_tex", "file.new_from_template", "file.recent")]
    assert all(31 <= h["y"] - h["height"]/2 and h["y"] + h["height"]/2 <= 377 for h in actions)
    assert all(a["y"] + a["height"]/2 < b["y"] - b["height"]/2 for a, b in zip(actions, actions[1:]))
    if opts.capture:
        s.snapshot("Compact folder")
    # A release over a replacement row must not open either path.
    h = actions[0]
    s.post("pointer", "down", h["x"], h["y"])
    src = s.path / "main.typ"
    other = s.path / "main.tex"
    src.rename(other)
    s.trigger("workspace.refresh")
    wait_for("new target", lambda: s.controls().get("workspace.main", {}).get("hint") == "Open main.tex")
    s.post("pointer", "up", h["x"], h["y"])
    assert not s.post("state")["chrome"]["tabs"]
    src.write_text(MAIN)
    s.trigger("workspace.refresh")
    wait_for("ambiguous main", lambda: "workspace.main" not in s.controls())
    assert {"file.open", "file.new", "file.new_tex", "file.new_from_template", "file.recent"} <= s.controls().keys()
    assert not s.post("state")["chrome"]["tabs"]
    other.unlink()
    s.trigger("workspace.refresh")
    wait_for("main restored", lambda: s.controls().get("workspace.main", {}).get("hint") == "Open main.typ")
    assert not git("status", "--porcelain")
    print("PASS compact project actions, stale press, ambiguous main and recovery", flush=True)


def playground(base, opts, theme):
    # Mirror preview_app.bundle: the seeded files live *inside* a dirty
    # checkout. A test-only ceiling at home would hide parent discovery.
    checkout = base / "Outer checkout"
    home = checkout / ".tiptoptyp/blood/preview-0123456789ab"
    env = git_environment(base)
    subprocess.run(["git", "init", "-q", "--initial-branch=outside", checkout], env=env, check=True)
    (checkout / "unrelated.typ").write_text("Unrelated edits\n")
    seed(home, repository=True)
    root = home / NAME
    origin = subprocess.check_output(["git", "remote", "get-url", "origin"], text=True, cwd=root, env=env).strip()
    assert Path(origin) == home / "remote.git" and Path(origin).is_dir()
    (root / "notes.md").write_text("Someone is editing this.\n")
    seed(home, repository=True)
    assert (root / "notes.md").read_text() == "Someone is editing this.\n"
    shutil.copytree(home / "profile", home / "prefs")
    with opened(home / "Playground/Playground.typ", opts, home, extra=("--ui-theme", theme), env=env) as s:
        s.post("resize", 1300, 860)
        empty = s.post("wait", "git", 12000)["git"]
        assert not any(empty[key] for key in ("error", "branch", "staged", "working", "hunks")), empty
        assert "git.push" not in s.controls()
        terminal.start(s, opts)
        terminal.run(s, 'git rev-parse --show-toplevel > found 2>/dev/null; echo $? > result')
        result = s.path.with_name("result")
        wait_for("Playground shell Git discovery", lambda: result.exists() and result.stat().st_size)
        assert result.read_text().strip() == "128" and not s.path.with_name("found").read_text()
        s.key("cmd+5")
        print("PASS Playground shelf and terminal ignore the enclosing checkout", flush=True)
        s.button("menu.file")
        assert s.menu_open("File")
        s.post("text", "recent")
        s.button("menu.item.file.recent")
        wait_for("recent workspace picker", lambda: s.menu_open("Local workspaces"))
        s.post("text", NAME)
        s.key("enter")
        wait_for("playground repository", lambda: "workspace.main" in s.controls())
        assert Path(s.post("state")["chrome"]["root"]).resolve() == root
        repo = s.post("wait", "git", 12000)["git"]
        assert repo["upstream"] == "origin/main" and repo["ahead"] == 1 and repo["staged"] == [PROOF]
        assert sorted(repo["working"]) == [CHAPTER, "notes.md"]
        for name, child in [("chapters", "initial.typ"), ("proofs", "duality.typ"), ("figures", "kernel.svg")]:
            click(s, name)
            wait_for(child, lambda: target(s, child))
        assert target(s, "Recent commits"), "Git history hidden while Files has unused space"
        floats = s.post("status")["status"]["floating"]
        if floats:
            x, y, _, height = floats[0]["bounds"]
            s.post("hover", x+5, y+height/2)
            if "status.dismiss" in s.controls():
                s.button("status.dismiss")
        if opts.capture:
            s.snapshot("Preview Git example")
        s.button("workspace.main")
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        assert s.focused("main.typ") and s.source() == MAIN
        print("PASS playground, isolated local origin, preserved work, File menu, recent example and render", flush=True)


def main():
    opts = configure(argparse.ArgumentParser())
    with tempfile.TemporaryDirectory(prefix="ttt repository ") as temp:
        base = Path(temp).resolve()
        root = base / NAME
        env = git_environment(base)
        git = create_example(base, env)
        (base / "prefs").mkdir()
        (base / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(PROFILE)}))
        theme = "ocean-light" if opts.interactive else "forest-dark"
        # The stage/unstage journey checks that no PDF exists. Keep its
        # checkout separate from the output created by the Save PDF journey.
        files = base / "files"
        shutil.copytree(base / "prefs", files / "prefs")
        with opened(root / "main.typ", opts, files, extra=("--ui-theme", theme), env=env) as s:
            open_files(s, opts)
        commit_in_shelf(base, opts, theme)
        paper = base / "publication"
        shutil.copytree(base / "prefs", paper / "prefs")
        paper_env = git_environment(paper)
        paper_git = create_example(paper, paper_env)
        with opened(paper / NAME / "main.typ", opts, paper, extra=("--ui-theme", theme), env=paper_env) as s:
            publication(s, opts, paper_git)
        with opened(root / "main.typ", opts, base, extra=("--ui-theme", theme), env=env) as s:
            check(s, opts, git)
        git("add", "--all")
        git("commit", "-m", "Check duality")
        git("push")
        # New profile to exercise opening a folder without a restored last document.
        clean = base / "clean"
        (clean / "prefs").mkdir(parents=True)
        (clean / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(PROFILE)}))
        with opened(root, opts, clean, extra=("--ui-theme", theme), env=env) as s:
            folder(s, opts, git)
        playground(base, opts, theme)


if __name__ == "__main__":
    main()
