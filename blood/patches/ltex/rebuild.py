"""Rebuild the small LTeX+ 19.0.0 classpath overlay. No network access required."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
OUTPUT = HERE.parents[1] / "services/ltex-lazy-19.0.0.jar"
PACKAGE = Path("org/bsplines/ltexls/server")
SOURCES = {
    "DocumentChecker.kt": "9454112c20552a2ba85fb624c4c0c26d33eec740fcea10b7f6ce1f4ca517658a",
    "CompletionListProvider.kt": "4ea406c0758ccdaaf63313fddee7bcb49f6df686ab6bb4173815524489339c71",
}
COMPILER = {
    "kotlin-compiler-embeddable-2.4.20.jar": "cf97161430683fb9af96dc6a7017ffae1fe8737b80d12eee11f2fe3e76f8ded8",
    "kotlin-build-tools-api-2.4.20.jar": "47a622dce7231b1916334b69a00bc1094adf6577e6492f9f06b3d9c2450fe459",
    "kotlin-script-runtime-2.4.20.jar": "fc5a19df78be445d84e8352e0d01098a6a8181324aa50c6f7bf850338e81e1b4",
    "kotlin-daemon-embeddable-2.4.20.jar": "eef72cf8f17e6d98d33e5b7c7e1cab31a1cf5fc34084dd5e563e7b1f3ef53435",
    "kotlin-reflect-1.6.10.jar": "3277ac102ae17aad10a55abec75ff5696c8d109790396434b496e75087854203",
    "kotlinx-coroutines-core-jvm-1.8.0.jar": "9860906a1937490bf5f3b06d2f0e10ef451e65b95b269f22daf68a3d1f5065c5",
}


def checked(file, digest):
    if hashlib.sha256(file.read_bytes()).hexdigest() != digest:
        raise ValueError(f"Unexpected build input {file}")
    return file


def overlay(source, compiler, server, tmp):
    lib = server / "lib"
    base = checked(lib / "ltexls-plus-19.0.0.jar", "a8da18cabc94f7dc9971b9f145997a7a27d6babf9ad228cbfbd7227631533e1a")
    license_file = checked(source / "LICENSE.md", "94536a6248d4b2c02844716045ea6e4c3fb46ab799bc8fa1d200a21a857e48f7")
    for name, digest in SOURCES.items():
        shutil.copyfile(checked(source / "src/main/kotlin" / PACKAGE / name, digest), tmp / name)
    subprocess.run(["/usr/bin/patch", "-p1", "-F0", "-i", HERE / "detectors.patch"], cwd=tmp, check=True)
    jars = [checked(compiler / name, digest) for name, digest in COMPILER.items()]
    jars.extend([lib / "kotlin-stdlib-2.4.20.jar", lib / "annotations-13.0.jar"])
    java = server / "jdk-25.0.5.1+2/bin/java"
    subprocess.run([
        java, "-cp", os.pathsep.join(map(str, jars)), "org.jetbrains.kotlin.cli.jvm.K2JVMCompiler",
        "-no-stdlib", "-no-reflect", "-jvm-target", "21", "-module-name", "ltexls-plus",
        "-classpath", os.pathsep.join(map(str, sorted(lib.glob("*.jar")))),
        f"-Xfriend-paths={base}", "-d", "classes", *sorted(SOURCES),
    ], cwd=tmp, check=True)
    root = tmp / "classes"
    entries = {f.relative_to(root).as_posix(): f for f in (root / PACKAGE).glob("*.class")}
    entries.update({f"src/{PACKAGE}/{name}": tmp / name for name in SOURCES})
    entries["META-INF/LICENSE.md"] = license_file
    entries["META-INF/NOTICE.txt"] = HERE / "NOTICE.txt"
    result = tmp / "overlay.jar"
    with zipfile.ZipFile(result, "w") as archive:
        for name, file in sorted(entries.items()):
            archive.writestr(zipfile.ZipInfo(name), file.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    return result.read_bytes()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="LTeX+ 19.0.0 source checkout")
    parser.add_argument("compiler", type=Path, help="directory of pinned Maven Kotlin jars")
    parser.add_argument("server", type=Path, help="sh services/ltex.sh prepare output")
    parser.add_argument("--write", action="store_true", help="replace the vendored overlay after a successful build")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        data = overlay(args.source.resolve(), args.compiler.resolve(), args.server.resolve(), Path(tmp))
    print(hashlib.sha256(data).hexdigest(), OUTPUT.name)
    if args.write:
        OUTPUT.write_bytes(data)
    elif data != OUTPUT.read_bytes():
        raise SystemExit("The rebuilt overlay differs from the vendored file.")
