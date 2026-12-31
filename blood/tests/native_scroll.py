"""Exercise real AppKit scrollers in a disposable, visible Blood window."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
BOUNDS = re.compile(r"ui\.scroll\.bounds window=\d+ id=(\d+) x=([\d.-]+) y=([\d.-]+) top=([\d.-]+) w=([\d.-]+) h=([\d.-]+) style=(\d+) knob=([\d.-]+) kh=([\d.-]+) value=([\d.-]+)")


def wait_for(description, predicate, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        result = predicate()
        if result:
            return result
        time.sleep(0.1)
    raise RuntimeError(f"Timed out waiting for {description}")


def run(binary, mouse_binary=None):
    with tempfile.TemporaryDirectory(prefix="ttt native scroll ") as folder:
        folder = Path(folder)
        mouse = mouse_binary or folder / "mouse"
        if not mouse_binary:
            subprocess.run(["xcrun", "swiftc", "-module-cache-path", str(folder / "modules"),
                            str(ROOT / "blood/tests/native_scroll_mouse.swift"), "-o", str(mouse)], check=True)
        source = folder / "scroll.typ"
        source.write_text("".join(f'#text(font: "Missing Face {i}")[Example]\n' for i in range(100)) +
                          "".join(f"Line {i}: scrolling the document.\n" for i in range(500)))
        for i in range(100):
            (folder / f"chapter-{i:03}.txt").write_text(f"Chapter {i}\n")
        log = folder / "window.log"
        with log.open("w") as output:
            app = subprocess.Popen([binary, "--data-dir", folder / "prefs", "--pdfium", source],
                                   stdout=output, stderr=output,
                                   env={**os.environ, "TIPTOPTYP_UI_TRACE": "1"})
            try:
                def tracks():
                    if app.poll() is not None:
                        raise RuntimeError(f"App exited: {app.returncode}: {log.read_text()[-1000:]}")
                    return [tuple(map(float, row)) for row in BOUNDS.findall(log.read_text())]

                rows = wait_for("native editor and sidebar bounds", lambda: tracks() if len({r[1] for r in tracks()}) >= 2 else None)
                # The editor is rightmost and the sidebar leftmost in this layout.
                for name, x_position in (("editor", max(r[1] for r in rows)),
                                         ("sidebar", min(r[1] for r in rows))):
                    ticket, x, _, top, width, height, _, knob, knob_height, _ = next(
                        row for row in reversed(tracks()) if row[1] == x_position)
                    result = subprocess.run([str(mouse), str(app.pid), str(x + width / 2),
                                             str(knob + knob_height / 2), str(x + width / 2),
                                             str(top + height * .65)], capture_output=True, text=True, timeout=15)
                    if result.returncode:
                        raise RuntimeError(f"{name} mouse driver: {result.stderr.strip()}")
                    marker = f"ui.scroll.applied id={int(ticket)}"
                    def reversed_drag():
                        text = log.read_text()
                        values = [float(v) for v in re.findall(rf"ui\.scroll\.input window=\d+ id={int(ticket)} value=([\d.]+)", text)]
                        return marker in text and values and max(values) > .3 and values[-1] < .05
                    wait_for(f"native {name} drag and reversal", reversed_drag)
                    print(f"PASS native AppKit {name} scrollbar drag and reversal")
                existing = {row[0] for row in tracks()}
                result = subprocess.run([str(mouse), "--problems", str(app.pid)], capture_output=True, text=True, timeout=15)
                if result.returncode:
                    raise RuntimeError(f"Problems keyboard driver: {result.stderr.strip()}")
                panel = wait_for("native Problems scrollbar", lambda: next(
                    (row for row in reversed(tracks()) if row[0] not in existing), None), timeout=30)
                ticket, x, _, top, width, height, _, knob, knob_height, _ = panel
                result = subprocess.run([str(mouse), str(app.pid), str(x + width / 2),
                                         str(knob + knob_height / 2), str(x + width / 2),
                                         str(top + height * .65)], capture_output=True, text=True, timeout=15)
                if result.returncode:
                    raise RuntimeError(f"Problems mouse driver: {result.stderr.strip()}")
                wait_for("native Problems drag and reversal", reversed_drag)
                print("PASS native AppKit Problems scrollbar drag and reversal")
            except Exception:
                lines = log.read_text().splitlines()
                relevant = [line for line in lines if "ui.scroll." in line]
                print("Native scroll trace:", *relevant[-12:], sep="\n", flush=True)
                raise
            finally:
                app.terminate()
                try:
                    app.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--mouse", type=Path)
    args = parser.parse_args()
    run(args.binary.resolve(), args.mouse.resolve() if args.mouse else None)
