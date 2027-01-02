"""Keep hosted checks read-only and scoped to the Blood package and script tests."""
from pathlib import Path
import unittest

from workflows import workflow


class HostedChecks(unittest.TestCase):
    def test_scanner_covers_the_editor_on_push_pull_request_and_manual_runs(self):
        checks = workflow()
        self.assertCountEqual(checks["on"], ["push", "pull_request", "workflow_dispatch"])
        self.assertEqual(checks["permissions"], {"contents": "read"})
        scan = checks["jobs"]["blood-scanner"]
        self.assertNotIn("needs", scan)
        checkout, scanner = scan["steps"]
        self.assertRegex(checkout["uses"], r"^actions/checkout@[a-f0-9]{40}$")
        self.assertIs(checkout["with"]["persist-credentials"], False)
        self.assertRegex(scanner["uses"], r"^hashgraph-online/blood-scanner@[a-f0-9]{40}$")
        options = scanner["with"]
        root = Path(__file__).resolve().parents[1]
        for filename in ("package.blood", "package.lock"):
            self.assertTrue((root / options["plugin_dir"] / filename).is_file())
        self.assertEqual(options["fail_on_severity"], "high")

    def test_fast_lane_runs_only_local_audit_and_script_checks(self):
        fast = workflow()["jobs"]["fast"]
        self.assertNotIn("needs", fast)
        commands = [step["run"] for step in fast["steps"] if "check-local.sh" in step.get("run", "")]
        self.assertEqual(commands, ["sh scripts/check-local.sh audit", "sh scripts/check-local.sh fast"])


if __name__ == "__main__":
    unittest.main()
