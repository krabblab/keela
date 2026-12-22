"""Formatting must separate phases without changing embedded programs or literals."""

import ast
import importlib.util
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("spacing_engine", SCRIPTS / "spacing.py")
ENGINE = importlib.util.module_from_spec(SPEC)

SPEC.loader.exec_module(ENGINE)


class Spacing(unittest.TestCase):
    def test_python_phases_and_multiline_statements(self):
        source = '''def check():
    root = fixture()
    root.mkdir()
    result = run(
        root,
    )
    assert result.ok
    assert result.count == 1
    cleanup()
'''

        expected = '''def check():
    root = fixture()

    root.mkdir()

    result = run(
        root,
    )

    assert result.ok
    assert result.count == 1

    cleanup()
'''

        formatted = ENGINE.format_python(source)

        self.assertEqual(formatted, expected)
        self.assertEqual(ENGINE.format_python(formatted), formatted)
        self.assertEqual(ast.dump(ast.parse(source)), ast.dump(ast.parse(formatted)))

    def test_python_deletion_is_an_action_before_setup(self):
        source = '''def check(env):
    # Use the default backend.
    del env['AGENT']
    result = run(env)
    assert result.ok
'''

        expected = '''def check(env):
    # Use the default backend.
    del env['AGENT']

    result = run(env)

    assert result.ok
'''

        formatted = ENGINE.format_python(source)

        self.assertEqual(formatted, expected)
        self.assertEqual(ENGINE.format_python(formatted), formatted)

    def test_python_decorators_comments_and_fixtures(self):
        source = '''import unittest
class Example(unittest.TestCase):
    @decorate(
        "fixture",
    )
    def check(self):
        script = """let value = 1;
assert_eq!(value, 1);
if value > 0 {
    run();
}"""
        result = run(script)
        # Verify the result before cleanup.
        self.assertEqual(result, 1)
        self.assertTrue(result)
        cleanup()
'''

        formatted = ENGINE.format_python(source)

        self.assertEqual(ast.dump(ast.parse(source)), ast.dump(ast.parse(formatted)))
        self.assertIn('self.assertTrue(result)\n\n        cleanup()', formatted)
        self.assertIn('# Verify the result before cleanup.\n        self.assertEqual', formatted)
        self.assertEqual(ENGINE.format_python(formatted), formatted)

    def test_changed_mode_checks_only_files_changed_since_the_base(self):
        crowded = (
            "fn crowded() {\n    let a = 1;\n    if a == 1 {\n        go();\n    }\n"
            "    done();\n}\n"
        )

        with tempfile.TemporaryDirectory(prefix="keela spacing ") as directory:
            root = Path(directory)
            scripts = root / "keela-scripts"

            scripts.mkdir()

            for name in ("spacing.sh", "spacing.py"):
                shutil.copyfile(SCRIPTS / name, scripts / name)

            def git(*arguments):
                subprocess.run(
                    ["git", "-C", str(root), *arguments], check=True, capture_output=True
                )

            git("init", "-q")
            git("config", "user.email", "fixture@example.com")
            git("config", "user.name", "Fixture")

            # The person running the tests may sign every commit, with a key it cannot use here.
            git("config", "commit.gpgsign", "false")

            (root / "old.rs").write_text(crowded)

            git("add", ".")
            git("commit", "-q", "-m", "base")

            command = ["bash", str(scripts / "spacing.sh"), "--check", "--changed", "HEAD"]
            unchanged = subprocess.run(command, capture_output=True, text=True, timeout=30)

            self.assertEqual(unchanged.returncode, 0, unchanged.stderr)

            (root / "new file.rs").write_text(crowded)

            added = subprocess.run(command, capture_output=True, text=True, timeout=30)

            self.assertEqual(added.returncode, 1, added.stderr)
            self.assertIn("new file.rs", added.stderr)
            self.assertNotIn("old.rs", added.stderr)

            missing = subprocess.run(
                command[:-1] + ["no-such-base"], capture_output=True, text=True, timeout=30
            )

            self.assertNotEqual(missing.returncode, 0)

    def test_named_candidates_skip_ignored_missing_and_other_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            for name in ("a.py", "b.py", "c.txt", "target/d.py"):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text("")

            names = ["a.py", "b.py", "c.txt", "target/d.py", "gone.py"]

            self.assertEqual(ENGINE.candidates(root, names), [root / "a.py", root / "b.py"])
            self.assertEqual(len(ENGINE.candidates(root, [])), 2)

    def test_check_mode_rust_literals_and_idempotence(self):
        source = '''fn check() {
    let root = fixture();
    root.create();
    let result = run(
        root,
    );
    assert!(result.ok());
    assert_eq!(result.count(), 1);
    cleanup();
    let plugins = Plugins::default();
    plugins.insert(process).await;
    let original = plugins.get("channel").await.unwrap();
    assert!(original.ready());
    save(&destination, values)
        .unwrap();
    let reloaded = read_manifest(&root).unwrap();
    let environment = env_for(&reloaded).unwrap();
    assert!(environment.contains(&expected));
    assert!(
        !environment.contains(&previous)
    );
    assert!(ready(&root));
    remove_dir_all(root).unwrap();
    let status = match result {
        Ready => {
            prepare();
            true
        },
        Pending => false,
    };
    let raw = r##"first
assert!(fixture);
if condition {
    run();
}
"##;
    let quoted = "first
assert!(fixture);
if condition {
    run();
}
last";
    let brace = '}';
    let escaped = '\\'';
    let unicode = '\\u{7d}';
    /* outer
    /* nested */
    assert!(fixture);
    if condition {
        run();
    }
    */
    consume(raw, quoted, brace, escaped, unicode);
}
'''

        with tempfile.TemporaryDirectory(prefix="keela spacing ") as directory:
            root = Path(directory)
            scripts = root / "keela-scripts"

            scripts.mkdir()

            for name in ("spacing.sh", "spacing.py"):
                shutil.copyfile(SCRIPTS / name, scripts / name)

            rust = root / "sample.rs"

            rust.write_text(source)

            command = ["bash", str(scripts / "spacing.sh")]

            checked = subprocess.run(
                command + ["--check"], capture_output=True, text=True, timeout=30
            )

            self.assertEqual(checked.returncode, 1, checked.stderr)
            self.assertEqual(rust.read_text(), source)

            changed = subprocess.run(
                command, capture_output=True, text=True, timeout=30
            )

            self.assertEqual(changed.returncode, 0, changed.stderr)

            formatted = rust.read_text()
            phases = 'let root = fixture();\n\n    root.create();\n\n    let result'

            self.assertIn(phases, formatted)
            self.assertIn('assert_eq!(result.count(), 1);\n\n    cleanup();', formatted)
            self.assertIn('        },\n\n        Pending => false,', formatted)

            self.assertIn(
                'let plugins = Plugins::default();\n\n'
                '    plugins.insert(process).await;\n\n'
                '    let original = plugins.get("channel").await.unwrap();',
                formatted,
            )

            self.assertIn('assert!(original.ready());\n\n    save(', formatted)

            self.assertIn(
                'let reloaded = read_manifest(&root).unwrap();\n\n'
                '    let environment = env_for(&reloaded).unwrap();',
                formatted,
            )

            self.assertIn('assert!(environment.contains(&expected));\n\n    assert!(\n', formatted)
            self.assertIn('assert!(ready(&root));\n\n    remove_dir_all(root).unwrap();', formatted)

            literals = [('r##"', '"##'), ('let quoted = "first', 'last"'), ('/* outer', '    */')]

            for start, end in literals:
                before = source[source.index(start):source.index(end) + len(end)]

                self.assertIn(before, formatted)

            self.assertEqual(source.split(), formatted.split())

            checked = subprocess.run(
                command + ["--check"], capture_output=True, text=True, timeout=30
            )

            self.assertEqual(checked.returncode, 0, checked.stderr)
            self.assertEqual(rust.read_text(), formatted)

    def test_an_empty_rust_file_stays_empty(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scripts = root / "keela-scripts"

            scripts.mkdir()

            for name in ("spacing.sh", "spacing.py"):
                shutil.copyfile(SCRIPTS / name, scripts / name)

            rust = root / "empty.rs"

            rust.write_text("")

            for arguments in (["--check"], []):
                result = subprocess.run(
                    ["bash", str(scripts / "spacing.sh")] + arguments,
                    capture_output=True, text=True, timeout=30,
                )

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(rust.read_text(), "")

    def test_python_files_keep_their_encoding_and_line_endings(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = "def check():\r\n    name = 'caffè'\r\n    return name\r\n"
            path = root / "a.py"

            path.write_bytes(source.encode("utf-8"))

            command = [sys.executable, "-X", "utf8=0", str(SCRIPTS / "spacing.py"), str(root)]
            environment = dict(os.environ, LC_ALL="C", PYTHONUTF8="0")

            result = subprocess.run(
                command + ["false", "a.py"],
                capture_output=True, text=True, timeout=30, env=environment,
            )

            self.assertEqual(result.returncode, 0, result.stderr)

            fixed = path.read_bytes()

            self.assertIn("caffè".encode("utf-8"), fixed)
            self.assertNotIn(b"\r\r", fixed)


if __name__ == "__main__":
    unittest.main()
