"""Check the journey map, offscreen boundary and result reporting without any GUI."""
from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import journeys as j


class JourneyTests(unittest.TestCase):
    def test_map(self):
        _, _, items, suites = j.parity.assessment()
        self.assertEqual(items.keys(), j.parity.journeys())
        self.assertEqual(items["settings_links"][0], "Native")
        self.assertFalse(j.BOTH & j.ONCE)
        self.assertFalse((j.BOTH | j.ONCE) - suites)
        for name, (state, _, tests) in items.items():
            with self.subTest(journey=name):
                runs, separate = j.plan(set(j.parity.names(tests)), j.APP, True)
                self.assertEqual(bool(runs), state not in {"Deferred", "Removed"})
                self.assertEqual({r.suite for r in runs} | separate.keys(), set(j.parity.names(tests)))
                self.assertTrue(all("--use-mouse" not in r.args and r.suite != "tab_mouse" for r in runs))

    def test_modes_and_targets(self):
        subjects = {"tab_mouse", "missing", "git_ui", "github", "providers", "pdf_output", "live", "effects_pacing"}
        runs, other = j.plan(subjects, j.APP, True)
        self.assertEqual(set(other), {"tab_mouse", "missing"})
        self.assertEqual(len({r.command()[2] for r in runs}), 6)
        self.assertEqual([r.mode for r in runs if r.suite == "pdf_output"], ["default", "interactive"])
        self.assertEqual([r.args for r in runs if r.suite == "github"], [("--ui",)])
        for run in runs:
            self.assertEqual(run.binary, j.FIXTURES if run.suite in {"github", "providers"} else j.APP)
            self.assertEqual("--capture" in run.args, run.suite not in {"live", "git_ui", "github"})
            self.assertEqual("--interactive" in run.args, run.mode == "interactive")

    def test_dry_run_and_shared_suites(self):
        args = ["journeys.py", "tabs", "tab_drag", "--check", "tab_strip", "--plan"]
        stream = io.StringIO()
        with redirect_stdout(stream), patch.object(sys, "argv", args), patch.object(j, "execute") as execute:
            self.assertEqual(j.main(), 0)
            execute.assert_not_called()
        text = stream.getvalue()
        self.assertEqual(text.count("/tab_strip.py"), 2)
        self.assertNotIn("tab_mouse.py", text)
        self.assertIn("Separate check tab_mouse", text)

    def test_evidence(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(j, "ROOT", Path(tmp)):
            tool = Path(tmp) / "Editor with spaces"
            tool.write_bytes(b"A")
            runs, separate = j.plan({"repository", "tab_mouse"}, tool, True)
            selected = {"example": dict(state="Native", area="Repository", checks=["repository"])}
            outcomes = [subprocess.CompletedProcess([], rc) for rc in [1, 0]]
            with redirect_stdout(io.StringIO()), patch.object(j.subprocess, "run", side_effect=outcomes):
                self.assertEqual(j.execute(runs, selected, separate), 1)
            report = next(Path(tmp).rglob("results.json"))
            data = json.loads(report.read_text())
            self.assertTrue(data["complete"])
            self.assertEqual([row["exit"] for row in data["runs"]], [1, 0])
            self.assertTrue(all(row["build"] == j.digest(tool) for row in data["runs"]))
            index = report.with_name("index.md").read_text()
            self.assertIn("[repository default FAILED](repository-default.log)", index)
            self.assertIn("[repository interactive](repository-interactive.log)", index)
            self.assertIn("physical mouse", index)

    def test_build_replaced(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(j, "ROOT", Path(tmp)):
            tool = Path(tmp) / "ttt"
            tool.write_bytes(b"A")
            runs, _ = j.plan({"status"}, tool, False)

            def replace(*args, **kwargs):
                tool.write_bytes(b"B")
                return subprocess.CompletedProcess([], 0)

            with redirect_stdout(io.StringIO()), patch.object(j.subprocess, "run", side_effect=replace):
                with self.assertRaisesRegex(SystemExit, "Build changed"):
                    j.execute(runs, {}, {})
            report = next(Path(tmp).rglob("results.json"))
            self.assertFalse(json.loads(report.read_text())["complete"])
            self.assertFalse(report.with_name("index.md").exists())


if __name__ == "__main__":
    unittest.main()
