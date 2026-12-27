"""Exercise the macOS Biber launch contract with real universal and thin executables."""
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import platform
import subprocess
import tempfile

HELPER = Path(__file__).resolve().parents[1] / "services/biber.sh"
FAILURE = "biber: extracting arm64 binary with lipo failed (wstatus=256)"
PROGRAM = r"""
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    int original = !strcmp(argv[0], getenv("ORIGINAL"));
    printf("%s\n%s\n%s\n", argv[0], getenv("PATH"), getenv("PAR_GLOBAL_TMPDIR"));
    for (int i = 1; i < argc; ++i) puts(argv[i]);
    fprintf(stderr, "%s\n", original ? getenv("MESSAGE") : "native attempt");
    return original ? atoi(getenv("STATUS")) : 7;
}
"""


def main():
    with tempfile.TemporaryDirectory(prefix="Biber's tools ") as folder:
        root = Path(folder).resolve()
        tools = root / "adapters"
        tools.mkdir()
        exe = root / "biber"
        source = root / "fixture.c"
        source.write_text(PROGRAM)
        subprocess.run(["xcrun", "clang", "-arch", "arm64", "-arch", "x86_64",
                        source, "-o", exe], check=True)
        args = ["--cache", "a 'quoted' file", "$(exit 9)", "中文", ""]
        user_path = os.environ["PATH"]
        path = f"{tools}:{user_path}"

        def launch(message, status=255, program=exe):
            env = dict(os.environ, ORIGINAL=str(program), STATUS=str(status), MESSAGE=message,
                       PATH=path, PAR_GLOBAL_TMPDIR=str(root))
            return subprocess.run(["/bin/sh", HELPER, tools, program, *args], env=env,
                                  capture_output=True, text=True, timeout=10)

        # A real installation may work without unpacking again.
        original = [str(exe), f"{root}:{user_path}", str(root), *args]
        for status, message in [(0, "already cached"), (1, FAILURE), (255, "some other error"),
                                (255, "helper: extracting arm64 binary with lipo failed (wstatus=256)")]:
            r = launch(message, status)
            assert (r.returncode, r.stderr, r.stdout.splitlines()) == (status, message + "\n", original), r
        assert not list(tools.glob("*/biber"))
        with ThreadPoolExecutor(2) as pool:
            results = list(pool.map(launch, [f"{root}/{FAILURE}", FAILURE.replace("arm64", "x86_64")]))
        slices = set()
        for r in results:
            assert r.returncode == 7 and r.stderr == "native attempt\n", r
            lines = r.stdout.splitlines()
            assert lines[:len(original)] == original, r
            thin = Path(lines[len(original)])
            assert thin.parent.parent == tools and thin.name == "biber" and thin not in slices, thin
            slices.add(thin)
            assert lines[len(original)+1:] == [f"{thin.parent}:{root}:{user_path}", str(root), *args], r
            assert subprocess.check_output(["/usr/bin/lipo", "-archs", thin], text=True).strip() == platform.machine()
        print("PASS Biber exit and cause guard, concurrent native slices, literal arguments, PATH and cache")
        # Even a matching diagnostic cannot turn a custom script into a MacTeX launcher.
        custom = root / "custom"
        exe.rename(custom)
        thin = next(iter(slices))
        for program in (custom, thin):
            r = launch(FAILURE, program=program)
            assert r.returncode == 255 and r.stderr == FAILURE + "\n", r
            assert r.stdout.splitlines() == [str(program), path, str(root), *args], r
        exe.write_text('#!/bin/sh\n# -extract_family\nprintf "%s\\n" "$PATH"\necho "$MESSAGE" >&2\nexit 255\n')
        exe.chmod(0o700)
        r = launch(FAILURE)
        assert (r.returncode, r.stdout, r.stderr) == (255, path + "\n", FAILURE + "\n"), r
        assert set(tools.glob("*/biber")) == slices
        print("PASS thin and renamed executables and custom scripts bypass extraction")


if __name__ == "__main__":
    main()
