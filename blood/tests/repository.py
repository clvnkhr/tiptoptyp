"""An existing repository, nested Files rows and the matching Git shelf."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from document import configure, opened, wait_for
from explorer import target

MAIN = """#set page(width: 16cm, height: 21cm, margin: 1.6cm)
#set text(size: 12pt)

= The heat equation

#include "chapters/initial.typ"
#include "chapters/solutions.typ"
"""
CHAPTER = "chapters/initial.typ"
PROOF = "chapters/proofs/duality.typ"
PROFILE = {"auto_save": False, "floating_status_history": False, "ltex": {"enabled": False}, "english_grammar": False}


def fixture(base, root, env):
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root, env=env, stderr=subprocess.STDOUT, timeout=8)

    def write(name, text):
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    git("init", "--bare", "--initial-branch=main", base / "remote.git")
    git("init", "--initial-branch=main")
    git("config", "--local", "user.name", "Editor")
    git("config", "--local", "user.email", "editor@example.invalid")
    write("main.typ", MAIN)
    write(CHAPTER, "== Initial data\n\nWe prescribe $u(0, x) = f(x)$.\n")
    write("chapters/solutions.typ", "== The solution\n\n$ partial_t u = Delta u $\n")
    write("chapters/proofs/energy.typ", "=== Energy estimate\n")
    write("figures/kernel.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><circle cx="40" cy="40" r="32"/></svg>\n')
    write("refs.bib", "@book{evans, title={Partial Differential Equations}, author={Evans, Lawrence C.}, year={2010}}\n")
    write("README.md", "# Heat equation\n")
    write(".gitignore", "*.pdf\n")
    git("add", "--all")
    git("commit", "-m", "Write initial notes")
    git("remote", "add", "origin", base / "remote.git")
    git("push", "--set-upstream", "origin", "main")
    write("chapters/solutions.typ", "== Fundamental solution\n\n$ partial_t u = Delta u $\n\nFor positive times, the solution is smooth.\n")
    git("add", "chapters/solutions.typ")
    git("commit", "-m", "Explain smoothing")
    write(PROOF, "=== Duality\n")
    git("add", PROOF)
    write(CHAPTER, "== Initial data\n\nWe prescribe $u(0, x) = f(x)$ for every $x in RR^n$.\n")
    write("notes.md", "# Open problems\n")
    return git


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
    assert menu["bounds"][1] >= target(s, "main")["y"] + 11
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


def main():
    opts = configure(argparse.ArgumentParser())
    with tempfile.TemporaryDirectory(prefix="ttt repository ") as temp:
        base = Path(temp).resolve()
        root = base / "Heat equation"
        root.mkdir()
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_CEILING_DIRECTORIES=str(base), GIT_TERMINAL_PROMPT="0")
        git = fixture(base, root, env)
        (base / "prefs").mkdir()
        (base / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(PROFILE)}))
        theme = "ocean-light" if opts.interactive else "forest-dark"
        with opened(root / "main.typ", opts, base, extra=("--ui-theme", theme), env=env) as s:
            check(s, opts, git)


if __name__ == "__main__":
    main()
