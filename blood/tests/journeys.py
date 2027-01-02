"""Run mapped tiptoptyp desktop checks without requesting the system pointer."""
import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import time

import parity

ROOT = parity.ROOT
TESTS = ROOT / "blood/tests"
APP = ROOT / "blood/out/ttt"
FIXTURES = ROOT / "blood/out/ttt-fixtures"

# Reviewed entry points only. Adding a reference to the feature map cannot
# authorize another executable, the mouse test, or a new command argument.
BOTH = set("""
action_menus ai_commit ai_edits ai_offline ai_settings apple_model appearance assets caret_resize comfy gestures inline_edits scroll_tracks autofix bibliography chooser compiler_warnings
completion_details completions context desktop directional document_fonts downloads editor editor_groups equation_tags
effect_gallery effects input_latency key_repeat embedded encoding explorer external_files filters find fonts form_fields formatting
git_diff_ui git_ui guide handwriting help helper_shutdown highlights history_archive imported_themes labels
latexdiff ltex macros markdown menus mitex packages palette panels parking pdf_output
preview_fields preview_find preview_follow preview_jump preview_links preview_local_files preview_pixels previews
printing project_fonts projects providers rail_search reading reference_gallery references
reload rename repository resize save_conflict save_io scene_inventory scene_parity scenes
services settings_fields settings_hint settings_links settings_search shelves shortcuts status
sticky syntax tab_strip tables template_inputs terminal tex_hints tex_warnings theme_gallery
thumbnails tool_profiles toolbar tools undo unicode_checks water water_pacing window_alignment window_input
window_themes workspace_watch writing
""".split())
ONCE = set("""
capture_options citation equations footprint live overleaf overleaf_auth overleaf_bridge overleaf_detach
overleaf_drop overleaf_files overleaf_link overleaf_link_ui overleaf_queue overleaf_remote
overleaf_sync package_refresh presence retention source_languages synctex terminal_icons tex tex_builds
tex_ui versions
""".split())
FIXTURE_ONLY = {"ai_commit", "ai_edits", "ai_settings", "apple_model", "providers", "package_refresh", "github"}
NO_CAPTURE = {"overleaf_bridge", "desktop", "git_ui", "live", "tables", "tex_builds", "overleaf_sync"}
SEPARATE = {
    "feature_memory": "opt-in matched runs with installed grammar helpers",
    "tab_mouse": "physical mouse, explicit opt-in only",
    "packaged": "requires a signed application bundle",
    "recognition": "independent numerical reference environment",
    "github_fixture": "private provider exercised by github",
}


@dataclass(frozen=True)
class Run:
    suite: str
    mode: str
    binary: Path
    args: tuple

    def command(self):
        return [sys.executable, "-B", str(TESTS / (self.suite + ".py")), *self.args]


def plan(checks, binary, capture):
    runs, separate = [], {}
    for name in sorted(checks):
        target = FIXTURES if name in FIXTURE_ONLY else binary
        if name in BOTH or name in ONCE or name == "effects_pacing":
            base = ("--binary", str(target))
            if capture and name not in NO_CAPTURE:
                base += ("--capture",)
            if name != "effects_pacing":
                runs.append(Run(name, "default", target, base))
            if name not in ONCE:
                runs.append(Run(name, "interactive", target, (*base, "--interactive")))
        elif name == "github":
            runs.append(Run(name, "fixture", target, ("--ui",)))
        elif name in {"git", "settings", "compile"}:
            runs.append(Run(name, "cli", target, (str(target),)))
        else:
            separate[name] = SEPARATE.get(name, "standalone service or benchmark")
    return runs, separate


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def summary(result):
    """Link the outcomes we actually observed. A mapping is never a pass."""
    links = {}
    rows = result["runs"]
    failed = sum(row["exit"] != 0 for row in rows)
    lines = ["# Blood desktop results", "",
             f"{len(rows)-failed} checks passed, {failed} failed. "
             "A check may serve multiple journeys. Native entries still need a real device, service or desktop. "
             "The modes identify driver arguments. Each log records its own renderer checks.", "",
             "[Commands, hashes and exit codes](results.json)", ""]
    for path, sha in sorted(result["builds"].items()):
        lines.append(f"- `{Path(path).name}` at `{sha}`")
    for row in rows:
        name = row["check"]
        label = name + " " + row["mode"] + (" FAILED" if row["exit"] else "")
        links.setdefault(name, []).append(f"[{label}]({row['log']})")
    if result["journeys"]:
        lines += ["", "## Mapped journeys"]
        parity.table(lines, ["Rust name", "Area", "Scope", "Blood checks"])
        for name, item in result["journeys"].items():
            chosen = [link for key in item["checks"] for link in links.get(key, [])]
            parity.row(lines, f"`{name}`", item["area"], item["state"], ", ".join(chosen) or "—")
    if result["separate"]:
        lines += ["", "## Outside this run", ""]
        for key, note in result["separate"].items():
            lines.append(f"- `{key}` · {note}")
    lines += ["", "## All logs", ""]
    for group in links.values():
        lines.append("- " + ", ".join(group))
    return "\n".join(lines)+"\n"


def execute(runs, selection, separate):
    hashes = {str(p): digest(p) for p in {r.binary for r in runs}}
    folder = ROOT / ".tiptoptyp/blood"
    folder.mkdir(parents=True, exist_ok=True)
    dest = Path(tempfile.mkdtemp(dir=folder, prefix="journeys-"))
    report = dest / "results.json"
    result = dict(journeys=selection, separate=separate, builds=hashes, runs=[], complete=False)
    print("Evidence", dest, flush=True)
    env = {key: value for key, value in os.environ.items()
           if not key.startswith("TIPTOPTYP_UI_") and key != "PYTHONOPTIMIZE"}
    for i, run in enumerate(runs, 1):
        log = dest / f"{run.suite}-{run.mode}.log"
        print(f"[{i}/{len(runs)}] {run.suite} {run.mode}", end=" ", flush=True)
        start = time.monotonic()
        with log.open("w") as stream:
            proc = subprocess.run(run.command(), cwd=ROOT, env=env, stdout=stream, stderr=subprocess.STDOUT)
        passed = proc.returncode == 0
        result["runs"].append(dict(check=run.suite, mode=run.mode, build=hashes[str(run.binary)],
                                   command=run.command(), exit=proc.returncode, log=log.name,
                                   seconds=round(time.monotonic()-start, 3)))
        report.write_text(json.dumps(result, indent=2)+"\n")
        print("ok" if passed else f"failed, see {log}", flush=True)
        if digest(run.binary) != hashes[str(run.binary)]:
            raise SystemExit(f"Build changed during {run.suite}. Discard the mixed run.")
    result["complete"] = True
    report.write_text(json.dumps(result, indent=2)+"\n")
    failures = sum(row["exit"] != 0 for row in result["runs"])
    overview = dest / "index.md"
    overview.write_text(summary(result))
    print(len(runs)-failures, "passed,", failures, "failed.", overview)
    return 1 if failures else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("journeys", nargs="*", help="Rust journey names from the parity inventory")
    parser.add_argument("--check", action="append", default=[], help="also run a named Blood check")
    parser.add_argument("--all", action="store_true", help="select all mapped desktop journeys")
    parser.add_argument("--list", action="store_true", help="list the journey names and checks")
    parser.add_argument("--plan", action="store_true", help="print the commands without running them")
    parser.add_argument("--capture", action="store_true", help="retain viewport evidence where supported")
    parser.add_argument("--binary", type=Path, default=APP, help="editor executable for regular checks")
    args = parser.parse_args()
    _, _, journeys, suites = parity.assessment()
    if args.list:
        for key, (state, title, tests) in sorted(journeys.items()):
            print(f"{key}\t{state}\t{title}\t{tests}")
        return 0
    if not (args.journeys or args.all or args.check):
        parser.error("choose a journey, --check, --all, or --list")
    unknown = (set(args.journeys) - journeys.keys()) | (set(args.check) - suites)
    if unknown:
        parser.error("unknown journey or check " + ", ".join(sorted(unknown)))
    checks = set(args.check)
    selected = {}
    for key in sorted(journeys if args.all else set(args.journeys)):
        state, title, tests = journeys[key]
        selected[key] = dict(state=state, area=title, checks=parity.names(tests))
        checks.update(parity.names(tests))
        print(f"{key} [{state}] {title}")
    runs, separate = plan(checks, args.binary.resolve(), args.capture)
    for key, reason in separate.items():
        print("Separate check", key, "·", reason)
    if not runs:
        parser.error("no offscreen check selected")
    if args.plan:
        for run in runs:
            print(shlex.join(run.command()))
        return 0
    for path in {r.binary for r in runs}:
        if not path.is_file() or not os.access(path, os.X_OK):
            parser.error(f"missing executable {path}")
    return execute(runs, selected, separate)


if __name__ == "__main__":
    sys.exit(main())
