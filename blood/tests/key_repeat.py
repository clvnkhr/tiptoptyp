"""Hold real Blood host keys in private windows. Never synthesize system input."""
import argparse
import hashlib
import json
import os
import platform
import select
import subprocess
import time

from document import EVIDENCE, configure, wait_for, workspace
from effects import PROFILE, quiet
from effects_pacing import distribution, effects_pacing_fixture
from resize import settled


def exercise(opts, renderer, mode):
    # Accented text and a surrogate pair force real byte/UTF-16 boundaries.
    large = effects_pacing_fixture(typst=True)
    source = ("= δ 🍎 é\n"+large)*4+"\n\n"+"test "*25
    fx = {"enabled": mode != "Off", "cursor_input": "Caret", "cursor_trail": "Wake",
          "cursor_afterburner": mode in ("Wake", "Full")}
    if mode == "Full":
        fx.update(density="High", actions={"delete": {"particles": "Supernova", "lingering": "Embers",
                                                      "glow": True, "flash": True, "shake": True}})
    profile = {**PROFILE, "english_grammar": False, "editor_effects": fx}
    with workspace("Held.typ", source, opts, profile=profile) as s:
        s.renderer(renderer)
        s.post("resize", 1512, 877)
        settled(s, 1)
        s.key("cmd+down")
        end = len(source.encode("utf-16-le"))//2
        assert s.selection() == [end, 0]
        quiet(s)
        s.post("latency", "begin")
        count, rate = 48, 60
        # Do not wait for a frame or a reply before posting the next key.
        # A slow app will accumulate a measurable tail after the last key.
        start = time.monotonic()
        times = []
        for i in range(count):
            time.sleep(max(0, start+i/rate-time.monotonic()))
            kind = "key" if i == 0 or opts.keys_only else "repeat"
            s.app.stdin.write(json.dumps(["window", kind, "editor", "backspace"])+"\n")
            s.app.stdin.flush()
            times.append(time.monotonic())
        replies = bytearray()
        deadline = time.monotonic()+15
        while replies.count(b"\n") < count:
            timeout = deadline-time.monotonic()
            assert timeout > 0 and select.select([s.app.stdout], [], [], timeout)[0], "key queue stalled"
            chunk = os.read(s.app.stdout.fileno(), 8192)
            assert chunk, "process exited during repeat"
            replies.extend(chunk)
        for line in replies.splitlines():
            result = json.loads(line)
            assert result["ok"] and result["isolated"] and not result["active"], result
        frames = s.post("latency")["frames"]
        tail = round((time.monotonic()-times[-1])*1000, 2)
        s.post("latency", "end")
        assert len(frames) == count
        if not opts.keys_only:
            assert all(f["ink"] == f["retained"] and f["deferred"] == fx["enabled"] for f in frames), frames[:2]
        stats = s.post("effects")["counts"]
        assert stats["burst_count"] == (count if fx["enabled"] else 0), stats
        assert s.selection() == [end-count, 0] and s.source() == source[:-count]
        quiet(s)
        # Once release and all effect timers have been processed, no more
        # characters can disappear. One undo must restore the entire run.
        assert s.source() == source[:-count]
        s.key("cmd+z")
        assert s.selection() == [end, 0] and s.source() == s.path.read_text() == source
        samples = {key: distribution([f[key] for f in frames])
                   for key in ("first_us", "model_us", "paint_us", "submit_us")}
        print("PASS", renderer, mode, f"{count} Backspaces at {rate} Hz,", len(source.encode()), "bytes,",
              "release to drain", tail, "ms,", samples["first_us"], "one undo", flush=True)
        return {"rate": rate, "bytes": len(source.encode()), "tail_ms": tail, "samples": samples,
                "times_us": [round((t-start)*1e6) for t in times], "frames": frames}


def semantics(opts, renderer):
    prefix, tail = "First α ", "é🍎️🐈" + "abcdefgh"*5
    source = prefix+tail
    fx = {"cursor_afterburner": True, "cursor_trail": "Ripple", "actions": {
        "delete": {"shake": True, "particles": "Splash"}}}
    with workspace("Repeat.typ", source, opts, profile={**PROFILE, "editor_effects": fx}) as s:
        s.renderer(renderer)
        settled(s, 1)
        s.key("cmd+down")
        # Bursts use the same one-at-a-time route as native EV_KEY.
        s.post("latency", "begin")
        s.post("window", "repeat", "editor", "backspace", 32)
        s.post("window", "repeat", "editor", "backspace", 11)
        assert s.source() == prefix, (s.selection(), s.source())
        assert s.selection() == [len(prefix), 0]
        s.post("window", "repeat", "editor", "left", 3)
        s.post("window", "repeat", "editor", "shift+right", 3)
        assert s.selection() == [len(prefix)-3, 3]
        samples = s.post("latency")["frames"]
        assert len(samples) == 49 and all(frame["ink"] == frame["retained"] for frame in samples)
        assert all(frame["deferred"] for frame in samples)
        s.key("cmd+z")
        assert s.source() == source
        s.select(len(prefix))
        s.post("window", "repeat", "editor", "delete", 3)
        assert s.source() == prefix+"abcdefgh"*5 and s.selection() == [len(prefix), 0]
        s.key("cmd+z")
        assert s.source() == source
        for n in (0, -1, 33):
            try:
                s.post("window", "repeat", "editor", "backspace", n)
            except RuntimeError as exc:
                assert "valid point or key" in str(exc)
            else:
                raise AssertionError("Invalid repeat accepted")
        quiet(s)
        assert s.source() == source
        print("PASS", renderer, "repeat bounds, graphemes, both deletions, arrow movement, selection and release", flush=True)


def markup(opts, renderer):
    # Repeating an edit on a row with an inline hint used to trigger
    # whole-file reflow plus two separate structural parses per stroke.
    source = '#set heading(numbering: "1.")\n= Test <first>\n\n' + effects_pacing_fixture(typst=True)
    source += "\n\nSee @first. "+"text "*20
    with workspace("HeldRef.typ", source, opts, profile={**PROFILE, "english_grammar": False}) as s:
        s.renderer(renderer)
        settled(s, 1)
        s.key("cmd+down")
        wait_for("reference hint", lambda: s.post("inline-hints")["hints"], 20)
        s.post("window", "repeat", "editor", "backspace", 24)
        assert s.source() == source[:-24]
        assert s.post("inline-hints")["hints"]
        s.post("paste", " [")
        def parsed():
            state = s.post("editor")
            return not state["structurePending"] and state["orphans"]
        wait_for("orphan eventually visible", parsed, 4)
        bad = s.post("editor")["orphans"]
        offset = len((source[:-24]+" ").encode("utf-16-le"))//2
        assert {"start": offset, "end": offset+1} in bad, bad
        s.post("window", "key", "editor", "backspace")
        wait_for("repaired document", lambda: not s.post("editor")["structurePending"], 4)
        assert not s.post("editor")["orphans"]
        s.restore()
        print("PASS", renderer, "retained reference hint, large-file structural refresh and repair", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--keys-only", action="store_true", help="Compare the same EV_KEY workload with older binaries")
    opts = configure(parser)
    renderer = "Tinymist" if opts.interactive else "PDFium"
    values = {"renderer": renderer, "binary": hashlib.sha256(opts.binary.read_bytes()).hexdigest(),
              "macOS": platform.mac_ver()[0], "cpu": subprocess.check_output(
                  ["/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip(),
              "scope": "Private host input through completed Metal offscreen frame. No physical screen latency."}
    if not opts.keys_only:
        semantics(opts, renderer)
        markup(opts, renderer)
    for mode in (("Wake",) if opts.keys_only else ("Off", "Default", "Wake", "Full")):
        values[mode] = exercise(opts, renderer, mode)
        name = f"key-repeat-{renderer}-{values['binary'][:12]}{'-keys' if opts.keys_only else ''}.json"
        (EVIDENCE / name).write_text(json.dumps(values, indent=2)+"\n")
