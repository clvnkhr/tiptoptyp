"""Exercise the Blood worker against disposable Git repositories. No network or system identity."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

APP = Path(sys.argv[1] if len(sys.argv)>1 else "out/tiptoptyp-dev").resolve()
with tempfile.TemporaryDirectory() as directory:
    home = Path(directory).resolve()
    project = home / "project"
    project.mkdir()
    path = project / '-一个 "test" file.typ'
    env = {k:v for k,v in os.environ.items() if not k.startswith("GIT_")}
    env.update(HOME=str(home), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
               GIT_CEILING_DIRECTORIES=str(home), GIT_TERMINAL_PROMPT="0", LC_ALL="C")
    def git(*args, cwd=project):
        return subprocess.check_output(["git","--literal-pathspecs",*args],cwd=cwd,env=env,timeout=8)

    def read(action="status", snapshot=None, expected="", active=path, workspace=project, **fields):
        with tempfile.TemporaryDirectory(dir=home) as scratch:
            data = dict(workspace=str(workspace), action=action, active=str(active), scratch=scratch, **fields)
            if snapshot:
                data.update(review=snapshot["review"], file=snapshot["file"])
            reply = subprocess.run([APP, "--git-worker"],input=json.dumps(data),capture_output=True,text=True,env=env,timeout=12)
            assert reply.returncode == 0, (action,reply.stderr[:300])
            parsed = json.loads(reply.stdout)
            assert expected in parsed["error"] if expected else not parsed["error"], (action, parsed["error"])
            return parsed

    fresh = read()
    assert not fresh["review"]["root"]
    path.write_bytes(b"one\r\ntwo\r\nthree")
    gitignore = project / ".gitignore"
    gitignore.write_text("*.tmp\n")
    metadata = project / ".tiptoptyp"
    metadata.mkdir()
    (metadata / "settings").write_text("local")
    configured = read("setup",fresh,author="Editor",email="editor@example.invalid",branch="main")
    assert configured["review"]["branch"] == "main"
    assert gitignore.read_text() == "*.tmp\n"
    assert ".tiptoptyp/" in (project / ".git/info/exclude").read_text()
    assert configured["file"]["editable"] and not configured["file"]["present"]
    assert len(configured["review"]["changes"]) == 2
    print("PASS fresh setup, unborn branch and app exclusions", flush=True)
    staged = read("stage_hunk",configured,replacement="draft 🐣\n")
    assert git("show",":"+path.name) == "draft 🐣\n".encode()
    removed = read("unstage_hunk",staged)
    assert not removed["file"]["in_index"]
    assert path.read_bytes() == b"one\r\ntwo\r\nthree"
    base = read("commit",removed,message="Initial project")
    assert not base["review"]["changes"] and base["file"]["before"] == "one\r\ntwo\r\nthree"
    print("PASS stage and unstage new file, then stage all and commit", flush=True)
    path.write_bytes(b"one\r\ntwo\r\n3")
    partial = read("stage",read(),paths=[path.name])
    staged = read("stage_hunk", partial, old={"start":0,"end":5},replacement="1\r\n")
    assert git("show",":"+path.name) == b"1\r\ntwo\r\n3"
    assert path.read_bytes() == b"one\r\ntwo\r\n3"
    restored = read("unstage_hunk",staged,old={"start":0,"end":5})
    assert git("show",":"+path.name) == b"one\r\ntwo\r\n3"
    assert restored["file"]["before"] == base["file"]["before"]
    read("stage_hunk",staged,old={"start":0,"end":5},expected="changed")
    print("PASS partial staging, Unicode and quoted paths, CRLF and stale review", flush=True)
    path.write_bytes(b"one\r\ntwo\r\nchanged")
    other = project / "untracked.typ"
    other.write_text("new")
    before = read()
    other.write_text("new external edit")
    read("revert",before,paths=[other.name],expected="changed")
    assert other.read_text() == "new external edit"
    after = read("revert", read(), paths=[path.name,other.name])
    assert path.read_bytes() == b"one\r\ntwo\r\n3" and not other.exists()
    assert git("show",":"+path.name) == b"one\r\ntwo\r\n3"
    assert (metadata / "settings").read_text() == "local"
    git("add", "-f", "--", ".tiptoptyp/settings")
    unsafe = read()
    assert unsafe["review"]["metadata"]
    read("commit",unsafe,message="blocked",expected="metadata")
    git("restore","--staged","--",".tiptoptyp/settings")
    print("PASS reviewed revert, anonymous new work, staged state and metadata guard", flush=True)
    remote = home / "remote.git"
    git("init","--bare","--initial-branch=main",str(remote))
    configured = read("setup",read(),author="Editor",email="editor@example.invalid",origin=str(remote))
    committed = read("commit",configured,message="Commit staged")
    pushed = read("push", committed)
    assert pushed["review"]["upstream"] == "origin/main"
    assert git("rev-parse","HEAD",cwd=remote) == git("rev-parse","HEAD")
    read("pull",read("fetch",pushed))
    print("PASS local origin, branch tracking, commit, push, fetch and fast-forward pull", flush=True)

    # Call the worker directly without the desktop's private Git ceiling.
    child = metadata / "blood/preview-0123456789ab/Playground"
    child.mkdir(parents=True)
    alias = home / "alias"
    alias.symlink_to(child, target_is_directory=True)
    nested = child / "Notes.typ"
    nested.write_text("new playground\n")
    path.write_text("outer changes\n")
    parent = read()
    assert parent["review"]["changes"][0]["path"] == path.name
    for folder in (child, alias):
        empty = read(workspace=folder, active=nested)
        assert empty["review"]["identity"] and not empty["review"]["root"]
        assert not empty["review"]["changes"] and not empty["recent"]
        read("stage", parent, expected="changed", workspace=folder, active=nested, paths=[path.name])
    local = read("setup", empty, workspace=child, active=nested, author="Playground",
                 email="playground@example.invalid", branch="preview")
    assert Path(local["review"]["root"]).resolve() == child and local["review"]["branch"] == "preview", local
    subsection = child / "chapters"
    subsection.mkdir()
    assert read(workspace=subsection, active=nested)["review"]["root"] == local["review"]["root"]
    assert not git("diff", "--cached", "--name-only") and read()["review"] == parent["review"]
    print("PASS private workspace, alias, rejected outer write and nested setup", flush=True)
