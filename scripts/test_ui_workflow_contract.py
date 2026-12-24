"""Keep CI selectors aligned with the maintained native and detector lanes."""
import importlib.util
from contextlib import redirect_stdout
from io import StringIO
import json
import os
import subprocess
import tempfile
from unittest.mock import patch
from workflows import workflow
from pathlib import Path
import shlex
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("workflow_desktop_ui", ROOT / "scripts/test-desktop-ui.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class UiWorkflowContract(unittest.TestCase):
    # Focused checks deliberately require local models, external tools, native
    # input modes, or a separate stress/measurement/workspace-replacement workload. Every other leaf
    # belongs to the shared smoke session. This is policy, not an expansion of
    # selected_journeys() copied back into the assertion.
    FOCUSED_ONLY = {
        'liquid_selection', 'liquid_streaming', 'diagnostic_fix', 'diagnostic_fix_setup', 'ltex', 'settings_links',
        'tex_documentation', 'citation_import', 'latexdiff',
        'print_pdf', 'markdown_preview', 'pdf_link_preview', 'window_restore',
        'partial_zoom_stress', 'partial_cache_edges', 'partial_dividers',
        'rectangle', 'startup_preview', 'typing_particles', 'effects_pacing',
        'inactive_preview', 'workspace_switch', 'comment_controls', 'comment_controls_settings',
        'tex_magic', 'git_github', 'git_setup', 'overleaf_session', 'overleaf_local_files', 'overleaf_link',
        'parked_panes', 'status_notifications', 'dictionary_batch', 'vim_mode', 'save_conflict',
    }

    def test_every_selectable_leaf_resolves_to_one_real_implementation(self):
        leaves = set(runner.JOURNEY_NAMES) - {'all', 'tex'}
        self.assertEqual(len(runner.JOURNEY_NAMES), len(set(runner.JOURNEY_NAMES)))
        for name in sorted(leaves):
            with self.subTest(journey=name):
                self.assertEqual(runner.selected_journeys(name), [name])
                method = getattr(runner.Journey, name, None)
                self.assertTrue(callable(method), 'registered but not executable')
                self.assertEqual(method.__name__, name)

    def test_aggregate_has_no_duplicates_aliases_or_hidden_external_dependencies(self):
        expanded = runner.selected_journeys('all')
        self.assertEqual(len(expanded), len(set(expanded)))
        expected = set(runner.JOURNEY_NAMES) - {'all', 'tex'} - self.FOCUSED_ONLY
        self.assertSetEqual(set(expanded), expected)
        self.assertLessEqual(self.FOCUSED_ONLY, set(runner.JOURNEY_NAMES))
        for group in (runner.LIQUID_JOURNEYS, runner.DIAGNOSTIC_FIX_JOURNEYS,
                      runner.DIAGNOSTIC_FIX_SETUP_JOURNEYS, runner.LTEX_JOURNEYS,
                      runner.SETTINGS_LINK_JOURNEYS, runner.LATEXDIFF_JOURNEYS,
                      runner.TEXDOC_JOURNEYS, runner.CITATION_JOURNEYS):
            self.assertLessEqual(set(group), self.FOCUSED_ONLY)

    def test_tex_alias_executes_exactly_the_registered_tex_group(self):
        self.assertEqual(runner.selected_journeys('tex'), list(runner.TEX_JOURNEYS))
        self.assertEqual(len(runner.TEX_JOURNEYS), len(set(runner.TEX_JOURNEYS)))
        self.assertLessEqual(set(runner.TEX_JOURNEYS), set(runner.selected_journeys('all')))

    def test_real_cli_prepares_exact_fixtures_before_the_native_launch_boundary(self):
        from desktop_ui_explorer_journeys import EXPLORER_FOLDER, EXPLORER_SEED, EXPLORER_NESTED
        from desktop_ui_vim_journey import SOURCE as VIM_SOURCE
        from desktop_ui_save_conflict_journey import FILENAME as SAVE_CONFLICT_FILE, SOURCE as SAVE_CONFLICT_SOURCE

        class LaunchObserved(BaseException):
            # main catches Exception to retain failure evidence. A boundary
            # sentinel exits without pretending a native process ever existed.
            pass

        for name, suffix, source, explorer, only in (
                ('all', '.typ', runner.PREVIEW_SOURCE, True, None),
                ('all', '.typ', runner.PREVIEW_SOURCE, False, ['images', 'dialogs']),
                ('explorer_files', '.txt', 'Desktop journey fixture.\n', True, None),
                ('diagnostic_fix_setup', '.txt', 'Desktop journey fixture.\n', False, None),
                ('overleaf', '.typ', runner.PREVIEW_SOURCE, False, None),
                ('startup_preview', '.typ', runner.PREVIEW_SOURCE, False, None),
                ('print_pdf', '.typ', runner.PREVIEW_SOURCE, False, None),
                ('vim_mode', '.txt', VIM_SOURCE, False, None),
                ('save_conflict', '.txt', SAVE_CONFLICT_SOURCE, False, None),
                ('tex', '.tex', runner.TEX_SOURCE, False, None)):
            with self.subTest(journey=name, only=only), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                executable = root / 'preserved-test-binary'
                executable.write_bytes(b'not executable app code')
                executable.chmod(0o700)
                launches = []
                preparation = []

                def prepare_only(command, **kwargs):
                    if command[0] == 'git':
                        self.assertNotIn('preflight', preparation)
                        preparation.append(command[0])
                        return subprocess.CompletedProcess(command, 0)
                    if command[-1] == 'preflight':
                        self.assertIn('--version', preparation)
                        preparation.append('preflight')
                        return subprocess.CompletedProcess(command, 0, '{"desktop":true}')
                    self.fail('unexpected external preparation: ' + repr(command))

                def read_metadata(command, **kwargs):
                    if command[-1] == '--version':
                        preparation.append('--version')
                        return 'tiptoptyp fixture-build\n'
                    if command == ['git', 'rev-parse', 'HEAD']:
                        return '0' * 40 + '\n'
                    if command == ['git', 'diff', '--stat']:
                        return ''
                    self.fail('unexpected metadata command: ' + repr(command))

                def launch(command, **kwargs):
                    self.assertEqual(preparation[-1], 'preflight')
                    launches.append(command)
                    directory = Path(kwargs['cwd'])
                    if name == 'startup_preview':
                        self.assertEqual(len(command), 1, 'startup must open no implicit document')
                        fixture = directory / 'journey.typ'
                    else:
                        fixture = Path(command[1])
                    self.assertEqual(fixture.parent, directory)
                    expected_name = {'vim_mode': 'vim-mode.txt', 'save_conflict': SAVE_CONFLICT_FILE}.get(name, 'journey' + suffix)
                    self.assertEqual(fixture.name, expected_name)
                    self.assertEqual(fixture.read_text(), source)
                    seed = directory / EXPLORER_FOLDER
                    self.assertEqual(seed.exists(), explorer)
                    if explorer:
                        self.assertEqual((seed / 'seed.txt').read_bytes(), EXPLORER_SEED)
                        self.assertEqual((seed / 'nested/payload.bin').read_bytes(), EXPLORER_NESTED)
                    self.assertEqual((directory / 'hunks.typ').exists(), name == 'all' and only is None)
                    self.assertEqual((directory / 'file-079.typ').exists(), name in ('all', 'overleaf') and only is None)
                    self.assertEqual(kwargs['env']['TIPTOPTYP_DESKTOP_TEST_DIR'], str(directory))
                    self.assertNotEqual(directory, ROOT)
                    raise LaunchObserved()

                argv = ['test-desktop-ui.py', '--journey', name, '--executable', str(executable)]
                for selected in only or []:
                    argv.extend(['--only', selected])
                with patch.object(runner, 'ROOT', root), patch.object(runner.sys, 'argv', argv), \
                        patch.object(runner.sys, 'platform', 'darwin'), \
                        patch.object(runner.platform, 'platform', return_value='fixture platform'), \
                        patch.dict(os.environ, {'SHELL': '/bin/zsh'}), \
                        patch.object(runner, 'prepare_native_driver', return_value=root / 'driver'), \
                        patch.object(runner.subprocess, 'run', side_effect=prepare_only), \
                        patch.object(runner.subprocess, 'check_output', side_effect=read_metadata), \
                        patch.object(runner.subprocess, 'Popen', side_effect=launch), \
                        redirect_stdout(StringIO()), self.assertRaises(LaunchObserved):
                    runner.main()
                self.assertEqual(len(launches), 1)
                receipts = list((root / '.tiptoptyp/desktop-ui-tests').glob('run-*/result.json'))
                self.assertEqual(len(receipts), 1)
                receipt = json.loads(receipts[0].read_text())
                self.assertFalse(receipt['passed'], 'preparation must never count as native evidence')
                self.assertEqual(receipt['journeys'], [])
                self.assertEqual(receipt['selection']['only'], only)
                self.assertEqual(receipt['selection']['planned'], runner.selected_journeys(name, only=only))
                self.assertIsNone(receipt['timing']['app_session_seconds'])
                self.assertGreaterEqual(receipt['timing']['preparation_seconds'], 0)

    def test_prepare_only_prints_the_exact_executable_without_touching_the_desktop(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            executable = root / 'preserved-test-binary'
            executable.write_bytes(b'not executable app code')
            executable.chmod(0o700)
            output = StringIO()
            argv = ['test-desktop-ui.py', '--prepare-only', '--executable', str(executable)]
            with patch.object(runner, 'ROOT', root), patch.object(runner.sys, 'argv', argv), \
                    patch.object(runner.sys, 'platform', 'darwin'), \
                    patch.object(runner.platform, 'platform', return_value='fixture platform'), \
                    patch.object(runner, 'prepare_native_driver', return_value=root / 'driver') as prepare, \
                    patch.object(runner.subprocess, 'run') as run, \
                    patch.object(runner.subprocess, 'check_output', side_effect=['fixture', 'head', '']), \
                    patch.object(runner.subprocess, 'Popen') as launch, redirect_stdout(output):
                runner.main()
            prepare.assert_called_once()
            run.assert_not_called()
            launch.assert_not_called()
            self.assertIn(f'Prepared executable: {executable}', output.getvalue())
            path, = (root / '.tiptoptyp/desktop-ui-tests').glob('run-*/result.json')
            receipt = json.loads(path.read_text())
            self.assertEqual(receipt['prepared_executable'], str(executable))
            self.assertFalse(receipt['passed'])
            self.assertIsNone(receipt['timing']['app_session_seconds'])

    def test_native_driver_cache_reuses_exact_build_and_keeps_it_on_compile_failure(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / 'scripts').mkdir()
            source = root / 'scripts/desktop-ui-driver.swift'
            source.write_text('original driver')
            evidence = root / 'evidence'
            evidence.mkdir()
            driver = evidence / 'desktop-ui-driver'
            swift_version = 'Swift version 6\nTarget: arm64-apple-macosx\n'

            def compile_driver(command, **kwargs):
                staged = Path(command[-1])
                self.assertNotEqual(staged, driver)
                staged.write_text(swift_version + Path(command[1]).read_text())
                staged.chmod(0o700)

            with patch.object(runner, 'ROOT', root), \
                    patch.object(runner.subprocess, 'check_output', side_effect=lambda *a, **k: swift_version), \
                    patch.object(runner.subprocess, 'run', side_effect=compile_driver) as compile:
                self.assertEqual(runner.prepare_native_driver(evidence), driver)
                self.assertEqual(runner.prepare_native_driver(evidence), driver)
                self.assertEqual(compile.call_count, 1)
                swift_version = 'Swift version 7\nTarget: arm64-apple-macosx\n'
                runner.prepare_native_driver(evidence)
                self.assertEqual(compile.call_count, 2)
                driver.write_text('external replacement')
                runner.prepare_native_driver(evidence)
                self.assertEqual(compile.call_count, 3)
                original = driver.read_bytes()
                source.write_text('new driver')
                compile.side_effect = subprocess.CalledProcessError(1, 'swiftc')
                with self.assertRaises(subprocess.CalledProcessError):
                    runner.prepare_native_driver(evidence)
                self.assertEqual(driver.read_bytes(), original)
                source.write_text('original driver')
                runner.prepare_native_driver(evidence)
                self.assertEqual(compile.call_count, 4)

    def test_native_dropdown_exposes_every_registered_choice_exactly_once(self):
        options = workflow("workflows/desktop-ui.yml")["on"]["workflow_dispatch"]["inputs"]["journey"]
        self.assertEqual(options["default"], "all")
        self.assertCountEqual(options["options"], runner.JOURNEY_NAMES)

    def test_independent_fast_lane_and_native_builds_share_the_local_runner(self):
        jobs = workflow()["jobs"]
        self.assertNotIn("needs", jobs["fast"])
        for job, modes in [("fast", ["audit", "fast"]), ("rust", ["rust", "features"])]:
            commands = [shlex.split(step["run"]) for step in jobs[job]["steps"]
                        if "run" in step and "check-local.sh" in step["run"]]
            self.assertEqual(commands, [["sh", "scripts/check-local.sh", mode] for mode in modes])


if __name__ == "__main__":
    unittest.main()
