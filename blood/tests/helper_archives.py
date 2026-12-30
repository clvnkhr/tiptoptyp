"""Offline contracts for the independent macOS tool pins and extraction."""
import hashlib
import io
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import mac_tools as tools


def archive(file, entries):
    with tarfile.open(file, "w:gz") as tar:
        for name, value in entries:
            entry = tarfile.TarInfo(name)
            if value is None:
                entry.type = tarfile.SYMTYPE
                entry.linkname = "../../external"
                tar.addfile(entry)
            else:
                entry.size = len(value)
                tar.addfile(entry, io.BytesIO(value))


class Helpers(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def test_offline_cache_checks_the_archive_and_payload(self):
        sha = hashlib.sha256(b"expected").hexdigest()
        pin = {"url": "https://github.com/example/tool/release.tgz", "sha256": sha}
        with self.assertRaises(FileNotFoundError):
            tools.download(pin, self.root, True)
        file = self.root / sha / "release.tgz"
        file.parent.mkdir()
        file.write_bytes(b"damaged")
        with self.assertRaises(ValueError):
            tools.download(pin, self.root, True)
        self.assertEqual(file.read_bytes(), b"damaged")
        file.write_bytes(b"expected")
        self.assertEqual(tools.download(pin, self.root, True), file)
        with self.assertRaises(ValueError):
            tools.verify(file, tools.PINS["pdfium"]["arm64"]["binary_sha256"])

    def test_archive_cannot_choose_paths_or_link_a_binary(self):
        file = self.root / "tool.tar.gz"
        archive(file, [("../external", b"oops"), ("tex-fmt", b"tool"), ("other", b"x")])
        tools.unpack("tex-fmt", file, self.root / "good")
        self.assertFalse((self.root / "external").exists())
        self.assertEqual([f.name for f in (self.root / "good").iterdir()], ["tex-fmt"])
        for entries in [[("tex-fmt", None)], [("tex-fmt", b"x"), ("tex-fmt", b"y")], [("other", b"x")]]:
            archive(file, entries)
            with tempfile.TemporaryDirectory(dir=self.root) as stage, self.assertRaises(ValueError):
                tools.unpack("tex-fmt", file, Path(stage))

    def test_pdfium_notices_and_both_releases(self):
        file = self.root / "pdfium.tgz"
        archive(file, [("lib/libpdfium.dylib", b"pdfium"), ("LICENSE", b"license")])
        with self.assertRaises(ValueError):
            tools.unpack("pdfium", file, self.root / "partial")
        original = (tools.HERE.parent / "toolchain/manifest.tsv").read_text()
        lines = [line.split() for line in tools.manifest(original) if not line.startswith("#")]
        for cpu, triple in tools.TRIPLES.items():
            for name in ("badness", "tex-fmt"):
                row, = [r for r in lines if r[:2] == [name, triple]]
                pin = tools.PINS[name]
                self.assertEqual(row[3:], [pin["version"], pin[cpu]["url"].split("/")[-1], pin[cpu]["sha256"]])
            for name in ("typst", "tinymist", "tectonic", "texlab"):
                row, = [r for r in lines if r[:2] == [name, triple]]
                self.assertIn(" ".join(row), original)


if __name__ == "__main__":
    unittest.main()
