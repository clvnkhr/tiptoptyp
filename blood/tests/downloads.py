"""Inspect and remove only disposable helper generations through Settings."""
import argparse
import fcntl
import json
import os
from pathlib import Path
import re

from document import configure, workspace, wait_for, ROOT
from packages import ready as packages
from settings_search import owner
from window_alignment import frame_check, PROFILE

SOURCE = "= Helper storage\n\nThis document stays open.\n"
CURRENT = "ltex.Fs5m12U9"
PREVIOUS = "ltex.A9hiD4mV"
BAD = "ltex.Z789Dcdh"
GH = "gh-2.106.0"
MARKER = "ltex-19-arm64.ready"


def seed(enabled):
    script = (ROOT / "blood/services/ltex.sh").read_text()
    shared, arm, intel = re.findall(r"(?:shared|runtime)=([0-9a-f]{64})", script)
    checks = (ROOT / "blood/download_scan.blood").read_text()
    assert all(value in checks for value in (shared, arm, intel)) and intel != arm
    digest = shared + (intel if "x86_64" in MARKER else arm)
    profile = {**PROFILE, "ltex": {"enabled": enabled}}
    data = {"prefs/app.ron": json.dumps({"tiptoptyp.settings.v1": json.dumps(profile)}),
            "prefs/helpers/" + MARKER: CURRENT + "\n", "prefs/helpers/" + BAD + "/digest": "foreign",
            "prefs/GitHub/gh-2.exe": "other", "prefs/GitHub/" + GH: "fixture",
            "prefs/GitHub/profile/hosts.yml": "untouched", "prefs/GitHub/receipts/record": "receipt",
            "prefs/packages-index.json": "[]"}
    for name in [CURRENT, PREVIOUS]:
        data[f"prefs/helpers/{name}/digest"] = digest + "\n"
        data[f"prefs/helpers/{name}/lib/jre"] = "runtime"
    return data


def ready(s, old=None):
    def finished():
        state = s.post("downloads")["downloads"]
        return state["state"] == "Ready" and old != state["epoch"]
    wait_for("helper inventory", finished)
    return s.post("downloads")["downloads"]


def refresh(s, use_button=False):
    old = s.post("downloads")["downloads"]["epoch"]
    if use_button:
        s.button("downloads.refresh")
    else:
        s.key("cmd+r")
    return ready(s, old)


def snap(s, group, label):
    group.append((dict(s.post("snapshot"), label=label), s.post("controls")["controls"], "Downloads"))


def ask(s, name):
    s.button("downloads.ask." + name)
    assert s.post("downloads")["confirm"] == name


def remove(s, text):
    old = s.post("downloads")["downloads"]["epoch"]
    s.button("downloads.remove")
    data = ready(s, old)
    assert text in data["notice"] and not s.post("downloads")["confirm"], data
    return data


def verify(opts, group):
    theme = "forest-dark" if opts.interactive else "ocean-light"
    with workspace("Downloads.typ", SOURCE, opts, seed(False), extra=("--ui-theme", theme)) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(2, 5)
        root = s.path.parent / "prefs"
        helpers, github = root / "helpers", root / "GitHub"
        keep = github / "profile/hosts.yml"
        before = owner(s)
        saved = (root / "app.ron").read_bytes()
        (helpers / PREVIOUS / "lib/external").symlink_to(keep)
        (helpers / "ltex.ZZZZZZZZ").symlink_to(helpers / CURRENT)
        (github / "gh-9.9.9").symlink_to(keep)
        (helpers / CURRENT / "lib/jre").write_bytes(b"sameold")
        with (helpers / CURRENT / "data").open("wb") as data:
            data.truncate(427_000_000)
        with (github / GH).open("ab") as binary:
            binary.truncate(33_500_000)
        s.key("cmd+,")
        s.button("Resources")
        s.button("Downloaded resources")
        state = ready(s)
        rows = state["index"]["items"]
        assert [r["name"] for r in rows] == [CURRENT, PREVIOUS, GH] and state["index"]["skipped"] == 1, state
        assert rows[0]["current"] and not rows[1]["current"] and rows[-1]["bytes"] == 33500000
        assert rows[0]["bytes"] == 427000136 and all(r["stamp"] and r["date"] for r in rows)
        s.button("downloads.copy." + CURRENT)
        assert Path(s.post("clipboard")["clipboard"]).samefile(helpers / CURRENT)
        untouched = (helpers / BAD).rename(helpers / "unmanaged")
        state = refresh(s, True)
        assert not state["index"]["skipped"]
        if opts.capture:
            snap(s, group, "helpers")
        ask(s, GH)
        s.key("escape")
        assert not s.post("downloads")["confirm"] and (github / GH).exists()
        ask(s, PREVIOUS)
        s.post("window", "deactivate")
        s.post("window", "activate", "settings")
        assert not s.post("downloads")["confirm"]
        ask(s, PREVIOUS)
        if opts.capture:
            snap(s, group, "confirm")
        refresh(s)
        assert not s.post("downloads")["confirm"]
        print("PASS three installations, exact sizes, untrusted links, copy, cancel, blur and refresh", flush=True)

        ask(s, CURRENT)
        original = helpers / CURRENT / "lib/jre"
        old = original.stat()
        replacement = original.with_suffix(".new")
        replacement.write_bytes(b"samenew")
        os.utime(replacement, ns=(old.st_atime_ns, old.st_mtime_ns))
        replacement.replace(original)
        remove(s, "changed")
        assert original.read_bytes() == b"samenew"
        ask(s, PREVIOUS)
        marker = helpers / MARKER
        marker.write_text(PREVIOUS + "\n")
        data = remove(s, "changed")
        assert data["index"]["items"][0]["name"] == PREVIOUS
        marker.write_text(CURRENT + "\n")
        refresh(s)
        with (github / GH).open("rb") as locked:
            fcntl.flock(locked, fcntl.LOCK_SH | fcntl.LOCK_NB)
            ask(s, GH)
            remove(s, "busy")
        assert (github / GH).is_file()
        print("PASS same-size replacement, changed active generation, busy lock and retry", flush=True)
        ask(s, GH)
        remove(s, "Moved to Trash")
        assert not (github / GH).exists() and keep.read_text() == "untouched"
        assert (github / "receipts/record").read_text() == "receipt" and (github / "gh-2.exe").read_text() == "other"
        ask(s, PREVIOUS)
        remove(s, "Moved to Trash")
        assert not (helpers / PREVIOUS).exists() and keep.read_text() == "untouched"
        assert marker.read_text() == CURRENT + "\n" and (untouched / "digest").read_text() == "foreign"
        ask(s, CURRENT)
        empty = remove(s, "Moved to Trash")
        assert not empty["index"]["items"] and not marker.exists() and not (helpers / CURRENT).exists()
        assert len(list(root.glob("Removed-*"))) == 3
        s.button("downloads.packages")
        assert packages(s)["filter"] == "Installed"
        assert s.post("downloads")["downloads"] is None
        s.key("escape")
        s.button("Downloaded resources")
        s.key("cmd+r")
        s.key("escape")
        s.button("Downloaded resources")
        assert not ready(s)["index"]["items"]
        s.key("escape")
        s.key("cmd+w")
        assert owner(s) == before and (root / "app.ron").read_bytes() == saved
        print("PASS isolated Trash, no dereferencing, marker cleanup, protected files, page departure and recovery", flush=True)


def enabled(opts, group):
    with workspace("Active.typ", SOURCE, opts, seed(True)) as s:
        s.post("setting", "downloads")
        s.key("return")
        ready(s)
        assert s.post("downloads")["enabled"] and "downloads.ask." + CURRENT not in s.controls()
        s.post("resize", 370, 280)
        if opts.capture:
            snap(s, group, "active")
        s.button("downloads.disable")
        wait_for("LTeX+ disabled", lambda: not s.post("downloads")["enabled"])
        assert (s.path.parent / "prefs/helpers" / CURRENT).is_dir()
        ask(s, CURRENT)
        s.button("downloads.cancel")
        s.key("end")
        view = s.post("downloads")
        assert view["offset"] == view["limit"] > 0 and "downloads.biber" in s.controls()
        if opts.capture:
            snap(s, group, "compact")
        s.key("home")
        s.key("escape")
        s.key("cmd+w")
        print("PASS active helper protection, explicit disable, compact scroll and cancellation", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--intel", action="store_true")
    options = configure(parser)
    if options.intel:
        MARKER = "ltex-19-x86_64.ready"
    frames = []
    verify(options, frames)
    enabled(options, frames)
    if frames:
        frame_check(options, frames, "downloads")
