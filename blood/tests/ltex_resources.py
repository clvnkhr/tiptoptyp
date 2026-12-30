"""Check repair, tamper detection and cancellation without a network connection."""
import json
import os
from pathlib import Path
import shlex
import signal
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / "toolchain/ltex"
SCRIPT = ROOT / "blood/services/ltex.sh"
CACHE = ROOT / "toolchain/cache"


def test(root):
    app = root / "blood"
    script = app / "services/ltex.sh"
    script.parent.mkdir(parents=True)
    copied = root / "toolchain/ltex"
    copied.mkdir(parents=True)
    out = app / "out"
    ready = out / "ltex-19-arm64.ready"
    for name in ("shared.tar.zst", "aarch64-apple-darwin.tar.zst"):
        (copied / name).symlink_to(ASSETS / name)

    def run(mode, ok=True):
        env = {**os.environ, "CLASSPATH_PREFIX": "untrusted"}
        process = subprocess.run(["sh", script, mode], capture_output=True, text=True, timeout=90, env=env)
        assert (process.returncode == 0) == ok, process.stderr
        return process.stdout.strip()

    original = SCRIPT.read_text()
    script.write_text(original)
    home = Path(run("prepare"))
    active = ready.read_text()
    assert home == out / active.strip() and (home / "bin/ltex-ls-plus").is_file()
    assert run("restore") == home.name
    assert set(out.glob("ltex.*")) == {home}

    # Inspect the launcher's environment without starting Java. Only the
    # verified overlay should reach the child, including under paths with spaces.
    launcher = home / "bin/ltex-ls-plus"
    saved = launcher.read_bytes()
    overlay = script.with_name("ltex-lazy-19.0.0.jar")
    try:
        launcher.write_text('#!/bin/sh\nprintf "%s" "${CLASSPATH_PREFIX-}"\n')
        assert not run("serve")
        overlay.write_bytes(SCRIPT.with_name(overlay.name).read_bytes())
        assert run("serve") == str(overlay)
        overlay.write_bytes(b"damaged")
        assert not run("serve")
    finally:
        launcher.write_bytes(saved)
    print("PASS verified detector overlay, missing and damaged fallback, inherited classpath isolation", flush=True)

    shared = copied / "shared.tar.zst"
    assert shared.is_symlink()
    shared.unlink()
    shared.write_bytes(b"damaged")
    run("restore", ok=False)
    assert ready.read_text() == active and set(out.glob("ltex.*")) == {home}
    print("PASS bundled verification, reuse, corrupt archive rejection and unchanged active installation", flush=True)

    # Replace only curl in the disposable test copy. Resolve URLs through
    # the manifest, retaining all checks on archive bytes and extraction.
    stub = root / "offline.sh"
    script.write_text(original.replace("/usr/bin/curl ", f"/bin/sh {shlex.quote(str(stub))} "))
    marker = root / "started"
    stub.write_text(f"touch {shlex.quote(str(marker))}\nexec /bin/sleep 30\n")
    worker = subprocess.Popen(["sh", script, "redownload"], start_new_session=True)
    try:
        end = time.monotonic() + 10
        while not marker.is_file() and time.monotonic() < end and worker.poll() is None:
            time.sleep(0.02)
        assert marker.is_file()
    finally:
        if worker.poll() is None:
            os.killpg(worker.pid, signal.SIGTERM)
        assert worker.wait(timeout=5) != 0
    assert ready.read_text() == active and set(out.glob("ltex.*")) == {home}
    print("PASS cancelled repair leaves no staging folder or pointer change", flush=True)

    meta = json.loads((ASSETS / "PROVENANCE.json").read_text())
    wants = [meta["upstream"], meta["java"]["upstream"][0]["asset"]]
    commands = ['while [ "$1" != --output ]; do shift; done', 'case "$3" in']
    for record in wants:
        url = record["url"]
        archive = CACHE / url.rsplit("/", 1)[-1]
        assert url in original and str(record["bytes"]) in original and record["sha256"] in original
        if not archive.is_file():
            print("SKIP optional upstream extraction, missing", archive.name)
            return
        commands.append(f'{shlex.quote(url)}) cp {shlex.quote(str(archive))} "$2" ;;')
    stub.write_text("\n".join(commands + ["*) exit 1 ;;", "esac", ""]))
    # Corrupt only the temporary copy. No redownload can publish until
    # the app accepts a completion for the right window and request.
    (home / "bin/ltex-ls-plus").write_bytes(b"corrupt")
    candidate = out / run("redownload")
    assert candidate.parent == out and candidate != home and ready.read_text() == active
    for file in ("bin/ltex-ls-plus", "jdk-25.0.5.1+2/bin/java", "jdk-25.0.5.1+2/lib/server/libjvm.dylib"):
        assert (candidate / file).read_bytes() == (Path(subprocess.check_output(
            ["sh", SCRIPT, "prepare"], text=True).strip()) / file).read_bytes()
    print("PASS original releases, SHA-256, Java bundle layout, executable bytes and staged repair", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="ttt resources ") as folder:
        test(Path(folder).resolve())
