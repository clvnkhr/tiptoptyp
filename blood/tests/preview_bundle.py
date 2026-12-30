"""Check the separate development bundle and the moving Preview link."""
from pathlib import Path
import plistlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from preview_app import APP, update_link
from standalone import IDENTITY, metadata


class DevelopmentBundle(unittest.TestCase):
    def test_persistent_profile_and_alternate_file_roles(self):
        tag = "0123456789ab"
        release = plistlib.loads(metadata())
        dev = plistlib.loads(metadata(tag))
        self.assertEqual(release["CFBundleIdentifier"], IDENTITY)
        self.assertNotIn("TTTDevelopmentBuild", release)
        self.assertEqual(dev["CFBundleIdentifier"], IDENTITY + ".dev")
        self.assertEqual(dev["TTTDevelopmentBuild"], tag)
        self.assertEqual(dev["CFBundleDisplayName"], "Tiptoptyp Dev")
        self.assertTrue(dev["TTTStandalone"])
        self.assertNotIn("TTTPreviewBuild", dev)
        self.assertEqual(dev["CFBundleDocumentTypes"], release["CFBundleDocumentTypes"])
        self.assertTrue(all(entry["LSHandlerRank"] == "Alternate" for entry in dev["CFBundleDocumentTypes"]))


class PreviewLink(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        base = Path(folder.name)
        self.latest = base / f"{APP}.app"
        self.old = base / f"{APP} 0123456789ab.app"
        self.new = base / f"{APP} abcd12345678.app"
        self.old.mkdir()
        self.new.mkdir()

    def test_updates_only_the_link(self):
        (self.old / "fixture").write_text("previous build")
        self.assertEqual(update_link(self.old), self.latest)
        self.assertEqual(self.latest.readlink(), Path(self.old.name))
        self.assertEqual(update_link(self.new), self.latest)
        self.assertEqual(update_link(self.new), self.latest)
        self.assertTrue(self.latest.samefile(self.new))
        self.assertEqual((self.old / "fixture").read_text(), "previous build")

    def test_repair_dangling_generated_link(self):
        self.latest.symlink_to(f"{APP} 111111111111.app")
        self.assertEqual(update_link(self.new), self.latest)
        self.assertTrue(self.latest.samefile(self.new))

    def test_preserve_other_link(self):
        self.latest.symlink_to("my application")
        self.assertIsNone(update_link(self.new))
        self.assertEqual(self.latest.readlink(), Path("my application"))

    def test_preserve_existing_bundle(self):
        self.latest.mkdir()
        stamp = self.latest.stat().st_ino
        self.assertIsNone(update_link(self.new))
        self.assertEqual(self.latest.stat().st_ino, stamp)


if __name__ == "__main__":
    unittest.main()
