"""Local-only Git example shared by the preview playground and UI journeys."""
import os
import subprocess
from pathlib import Path


NAME = "Heat equation"
MAIN = """#set page(width: 16cm, height: 21cm, margin: 1.6cm)
#set text(size: 12pt)

= The heat equation

#include "chapters/initial.typ"
#include "chapters/solutions.typ"
"""
CHAPTER = "chapters/initial.typ"
PROOF = "chapters/proofs/duality.typ"


def git_environment(base):
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_CEILING_DIRECTORIES=str(base),
               GIT_TERMINAL_PROMPT="0", GIT_ALLOW_PROTOCOL="file")
    return env


def create_example(base: Path, env):
    root = base / NAME
    root.mkdir()
    remote = base / "remote.git"
    remote.mkdir()

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root, env=env, stderr=subprocess.STDOUT, timeout=8)

    def write(name, text):
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    git("init", "--bare", "--initial-branch=main", remote)
    git("init", "--initial-branch=main")
    if Path(git("rev-parse", "--show-toplevel").decode().strip()).resolve() != root.resolve():
        raise ValueError("Git did not initialize the playground")
    git("config", "--local", "user.name", "Editor")
    git("config", "--local", "user.email", "editor@example.invalid")
    write("main.typ", MAIN)
    write(CHAPTER, "== Initial data\n\nWe prescribe $u(0, x) = f(x)$.\n")
    write("chapters/solutions.typ", "== The solution\n\n$ partial_t u = Delta u $\n")
    write("chapters/proofs/energy.typ", "=== Energy estimate\n")
    write("figures/kernel.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><circle cx="40" cy="40" r="32"/></svg>\n')
    write("refs.bib", "@book{evans, title={Partial Differential Equations}, author={Evans, Lawrence C.}, year={2010}}\n")
    write("README.md", "# Heat equation\n\nOpen main.typ to preview the manuscript. "
          "This example has a local origin, one unpushed commit and three changes. "
          "Try comparing the initial data or staging the notes.\n")
    write(".gitignore", "*.pdf\n")
    git("add", "--all")
    git("commit", "-m", "Write initial notes")
    git("remote", "add", "origin", remote)
    git("push", "--set-upstream", "origin", "main")
    write("chapters/solutions.typ", "== Fundamental solution\n\n$ partial_t u = Delta u $\n\nFor positive times, the solution is smooth.\n")
    git("add", "chapters/solutions.typ")
    git("commit", "-m", "Explain smoothing")
    write(PROOF, "=== Duality\n")
    git("add", PROOF)
    write(CHAPTER, "== Initial data\n\nWe prescribe $u(0, x) = f(x)$ for every $x in RR^n$.\n")
    write("notes.md", "# Open problems\n")
    return git
