from pathlib import Path
import subprocess
import tempfile
import unittest
from contextlib import chdir, redirect_stdout
from io import StringIO

from repository_lint import check, issues, regressions


class RepositoryLintTests(unittest.TestCase):
    def test_real_comments_only(self):
        for language, source in {
            "rust": 'let s = r#"// TODO"#; // TODO',
            "javascript": 'const s = "// TODO"; // TODO',
            "cpp": 'const char *s = "// TODO"; // TODO',
            "swift": 'let s = "// TODO" // TODO',
            "python": 's = "# TODO" # TODO',
            "bash": 'echo "# TODO" # TODO',
            "toml": 's = "# TODO" # TODO',
            "yaml": 's: "# TODO" # TODO',
        }.items():
            with self.subTest(language=language):
                self.assertEqual(list(issues(language, source.encode())), [(1, "untracked task", "TODO")])

    def test_docs_licenses_directives_and_explanations_are_not_code(self):
        self.assertFalse(list(issues("rust", b"""//! TODO
/// fn example() {}
// SPDX-License-Identifier: MIT
// SAFETY: ownership was transferred by Arc::into_raw.
fn f() {}""")))
        self.assertFalse(list(issues("bash", b'#!/bin/bash\n# shellcheck disable=SC2059\n')))
        self.assertEqual([rule for _, rule, _ in issues("rust", b"// let mut dead = 1;\n// Arrange")],
                         ["disabled code", "step narration"])

    def test_font_name_is_not_a_task_marker(self):
        self.assertFalse(list(issues("rust", b"// Bundled Hack faces keep fixed advances.")))
        for marker in ("HACK", "Hack:", "hack(owner)", "fixme", "Todo:", "XXX"):
            with self.subTest(marker=marker):
                source = f"// {marker} replace after migration".encode()
                self.assertEqual(list(issues("rust", source)), [(1, "untracked task", source[3:].decode())])

    def test_parsed_source_is_distinct_from_source_spelling_checks(self):
        source = b'include_str!("test.rs")'
        self.assertTrue(list(issues("rust", b'fn x(){let s = ' + source + b'.contains("x");}')))
        self.assertFalse(list(issues("rust", b'fn x(){let s = syn::parse_file(' + source + b');}')))
        self.assertFalse(list(issues("python", b"ast.parse(Path('script.py').read_text())")))
        self.assertEqual(len(list(issues("python", b"# def old_feature():"))), 1)
        for language, expression in [
            ("rust", b'fn x(){assert!(include_str!("mod.rs").contains("x"));}'),
            ("python", b"inspect.getsource(f)"),
            ("python", b"Path('view.rs').read_text()"),
            ("swift", b"CGDisplayCreateImage(0)"),
            ("rust", b'fn f(){ Command::new("screencapture"); }'),
            ("python", b"self.record('a', action='b')"),
            ("javascript", b"readFileSync('file.swift', 'utf8')"),
            ("bash", b"/usr/sbin/screencapture x.png"),
            ("python", b"subprocess.run(['screencapture', 'x.png'])"),
        ]:
            with self.subTest(expression=expression):
                self.assertEqual(len(list(regressions(language, expression, expression))), 1)

    def test_git_baseline_tracks_content_and_multiplicity_per_file(self):
        with tempfile.TemporaryDirectory() as root, chdir(root), redirect_stdout(StringIO()):
            def git(*args):
                subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=test@invalid",
                                "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", *args],
                               check=True, stdout=subprocess.DEVNULL)

            git("init", "-q")
            file = Path("first file.rs")
            debt = "// FIXME old\n"
            file.write_text(debt)
            git("add", ".")
            git("commit", "-qm", "initial")
            file.write_text("\n" + debt)
            self.assertFalse(check("HEAD"))
            file.write_text(debt * 2)
            self.assertTrue(check("HEAD"))
            file.write_text("// FIXME new\n")
            git("add", ".")
            self.assertTrue(check("HEAD"))
            file.write_text("")
            git("add", ".")
            self.assertFalse(check("HEAD"))
            other = Path("new.rs")
            other.write_text(debt)
            self.assertTrue(check("HEAD"))
            other.unlink()
            git("commit", "-qm", "retired")
            file.write_text(debt)
            self.assertTrue(check("HEAD"))


if __name__ == "__main__":
    unittest.main()
