"""Restart an isolated Blood editor with its actual v1 undo checkpoints."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

from document import configure, opened, wait_for
from versions import PROFILE


def filename(path):
    key = hashlib.sha256(bytes(path)).hexdigest()
    return path.parent / ".tiptoptyp" / f"undo-history-{key}.json.zst"


def archive(path):
    f = filename(path)
    assert f.is_file() and f.stat().st_mode & 0o777 == 0o600
    assert not list(f.parent.glob(".undo-*"))
    return json.loads(subprocess.check_output(["zstd", "-qdc", f]))


def tree(s):
    s.button("Undo History")
    wait_for("history loaded", lambda: not s.post("history")["archive"]["loading"])
    return s.post("history")["tree"]


def restarts(opts, root):
    path = root / "branches.typ"
    original = "This document has two alternate edits in its history."
    path.write_text(original)
    base = original + " 🍎"
    with opened(path, opts, root) as s:
        s.select(len(original))
        for suffix in (" 🍎", " first", " older"):
            s.post("paste", suffix)
        s.select(1, 2)
        s.button("Undo History")
        s.button("undo.1")
        s.post("paste", " other")
        s.button("undo.3")
        assert s.selection() == [1, 2]
        s.button("undo.1")
        s.key("cmd+shift+z")
        assert s.source() == base + " first"
        s.button("undo.4")
        s.key("cmd+s")
    # Quit immediately. Do not let a test wait for the worker hide a race.
    saved = base + " other"
    assert path.read_text() == saved
    data = archive(path)
    assert data["version"] == 1 and data["projection"] is None
    h = data["history"]
    assert h["current"] == 4 and h["next_sequence"] == 5
    assert [n["sequence"] for n in h["nodes"]] == list(range(5))
    assert [n["parent"] for n in h["nodes"]] == [None, 0, 1, 2, 1]
    assert h["nodes"][1]["cursor"]["primary"]["index"] == len(base)
    assert h["nodes"][1]["preferred"] == 4
    assert h["nodes"][2]["timestamp"]["secs_since_epoch"] > 0
    assert h["nodes"][4]["source"]["Splice"]["prefix"] == len(original)
    with opened(path, opts, root) as s:
        assert tree(s)["parents"] == [0, 0, 1, 2, 1]
        assert s.source() == saved
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.button("source")
        s.key("cmd+z")
        assert s.source() == base and s.selection() == [len(base) + 1, 0]
        s.key("cmd+shift+z")
        assert s.source() == saved
        s.button("undo.3")
        assert s.source() == base + " first older" and s.selection() == [1, 2]
        s.button("undo.4")
        assert s.source() == saved
        s.post("paste", "!")
        s.save(saved + "!")
        s.key("cmd+w")
        s.post("open", str(s.path))
        wait_for("saved graph after closing tab", lambda: s.post("history")["tree"]["current"] == 5)
        assert s.source() == saved + "!"
    assert archive(path)["history"]["current"] == 5
    print("PASS restart, immediate quit, Unicode cursors, deep branch choice and tab reopen", flush=True)


def legacy(opts, root):
    path = root / "legacy.txt"
    path.write_text("rootα")
    with opened(path, opts, root) as s:
        s.replace("")
        s.key("cmd+s")
    data = archive(path)
    # DefaultHasher over the empty byte slice hashes just the 64-bit length.
    assert data["fingerprint"] == 13646096770106105413, data["fingerprint"]
    file = filename(path)
    file.unlink()
    plain = file.with_suffix("")
    point = {"index": 5, "prefer_next_row": True}
    cursor = {"primary": point, "secondary": point, "h_pos": None}
    parent = {"parent": None, "preferred": 1, "source": "rootα", "cursor": cursor}
    current = {"parent": 0, "preferred": None, "source": "", "cursor": None}
    data["history"] = {"nodes": [parent, current], "current": 1}
    plain.write_text(json.dumps(data, ensure_ascii=False))
    with opened(path, opts, root) as s:
        assert tree(s)["parents"] == [0, 0]
        s.key("cmd+z")
        assert s.source() == "rootα" and s.selection() == [5, 0]
        s.key("cmd+shift+z")
        assert not s.source()
        s.post("paste", "again")
        s.key("cmd+s")
    restored = archive(path)
    assert restored["history"]["nodes"][0]["timestamp"] is None
    assert restored["history"]["nodes"][2]["timestamp"] is not None
    print("PASS legacy full snapshots and empty-file fingerprint", flush=True)

def refusal(opts, root):
    path = root / "branches.typ"
    saved = path.read_text()
    file = filename(path)
    original = file.read_bytes()
    payload = archive(path)
    with opened(path, opts, root) as s:
        assert tree(s)["current"] == 5

        def reject(raw, text=saved):
            s.key("cmd+w")
            file.write_bytes(raw)
            path.write_text(text)
            s.post("open", str(path))
            wait_for("reopen", lambda: s.focused(path.name))
            wait_for("read complete", lambda: not s.post("history")["archive"]["loading"])
            assert s.post("history")["tree"]["parents"] == [0]
            s.key("cmd+z")
            assert s.source() == text and path.read_text() == text

        reject(original[:-1])
        reject(original + original)
        reject(original, "Externally changed source")
        for change in (
                lambda d: d.update(projection="@preview/mitex:0.2.7"),
                lambda d: d.pop("version"),
                lambda d: d.update(version=2),
                lambda d: d.update(fingerprint=d["fingerprint"] + 1),
                lambda d: d["history"]["nodes"][1].update(parent=5),
                lambda d: d["history"]["nodes"][2].update(preferred=1),
                lambda d: d["history"]["nodes"][4].update(cursor=None),
                lambda d: d["history"]["nodes"][2]["source"]["Splice"].update(suffix=9999),
                lambda d: d["history"]["nodes"][2]["cursor"]["primary"].update(index=5000)):
            data = json.loads(json.dumps(payload))
            change(data)
            reject(subprocess.check_output(["zstd", "-q","-c"], input=json.dumps(data).encode()))
        s.key("cmd+w")
        file.write_bytes(original)
        s.post("open", str(path))
        wait_for("fresh exact checkpoint", lambda: s.post("history")["tree"]["current"] == 5)
        assert s.source() == saved
    print("PASS invalid, truncated, overlong, mismatched, cyclic and stale archives rejected with recovery", flush=True)


def projection(opts, root):
    from mitex import ALL, BUTTON, display, mode
    path = root / "projection.typ"
    original = ALL + '😀 Example #mi( \x60\\alpha\x60 ) and #mitex("x") tail\n'
    visible = ALL + '😀 Example $\\alpha$ and $ x $ tail\n'
    path.write_text(original)
    with opened(path, opts, root) as s:
        s.button(BUTTON)
        assert mode(s)["active"] and display(s) == visible
        s.select(visible.index("tail") + 1, 4)
        s.post("paste", "edited")
        s.save(original.replace("tail", "edited"))
    assert archive(path)["projection"] == "@preview/mitex:0.2.7"
    with opened(path, opts, root) as s:
        assert tree(s)["parents"] == [0] and not mode(s)["active"]
        s.button(BUTTON)
        wait_for("projected checkpoint", lambda: s.post("history")["tree"]["current"] == 1)
        s.key("cmd+z")
        assert s.source() == original and display(s) == visible
        assert s.selection() == [visible.index("tail") + 1, 4]
        s.key("cmd+shift+z")
        assert s.source() == path.read_text()
    print("PASS miTeX spelling, projection boundary and cursor", flush=True)


def nofollow(opts, root):
    folder = root / "links"
    folder.mkdir()
    other = root / "elsewhere"
    other.mkdir()
    path = folder / "links.txt"
    path.write_text("clean")
    link = folder / ".tiptoptyp"
    link.symlink_to(other, target_is_directory=True)
    with opened(path, opts, root) as s:
        s.replace("saved")
        s.key("cmd+s")
    assert path.read_text() == "saved" and not list(other.iterdir())
    link.unlink()
    link.mkdir()
    target = other / "target"
    target.write_text("never replace")
    file = filename(path)
    file.symlink_to(target)
    with opened(path, opts, root) as s:
        assert tree(s)["parents"] == [0]
        s.replace("saved again")
        s.key("cmd+s")
    assert path.read_text() == "saved again" and file.is_symlink() and target.read_text() == "never replace"
    print("PASS linked private directory and checkpoint bypassed, ordinary Save unaffected", flush=True)


def main():
    opts = configure(argparse.ArgumentParser())
    with tempfile.TemporaryDirectory(prefix="ttt restart ") as folder:
        root = Path(folder).resolve()
        (root / "prefs").mkdir()
        (root / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(PROFILE)}))
        restarts(opts, root)
        legacy(opts, root)
        refusal(opts, root)
        nofollow(opts, root)
        projection(opts, root)


if __name__ == "__main__":
    main()
