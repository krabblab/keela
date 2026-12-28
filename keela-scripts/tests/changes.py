"""Change selection tests exactly the packages a change can affect."""

import importlib.util
from pathlib import Path
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location('changes', ROOT / 'keela-scripts/changes.py')
changes = importlib.util.module_from_spec(SPEC)

SPEC.loader.exec_module(changes)

MEMBERS = {
    'keela-syntax': 'keela-syntax',
    'keela-types': 'keela-types',
    'keela-host': 'keela-host',
    'keela': 'keela',
}

DEPENDENCIES = {
    'keela-syntax': set(),
    'keela-types': {'keela-syntax'},
    'keela-host': set(),
    'keela': {'keela-types', 'keela-host'},
}


def select(*changed):
    return changes.select(list(changed), MEMBERS, DEPENDENCIES)


class SelectTests(unittest.TestCase):
    def test_documentation_and_assets_need_no_code_checks(self):
        self.assertEqual(select(
            'keela-host/README.md',
            'keela-handbook/decisions/types.md',
            'ROADMAP.md',
            'LICENSE',
            'keela-assets/brand/svg/keela-mark-green.svg',
            'keela-host/AGENTS.md',
        ), [])

    def test_pages_with_examples_run_them(self):
        for path in (
            'README.md',
            'keela-handbook/errors.md',
            'keela-handbook/language/types.md',
        ):
            with self.subTest(path=path):
                self.assertEqual(select(path), ['keela', 'keela-syntax', 'keela-types'])

    def test_a_package_selects_itself_and_its_dependents(self):
        self.assertEqual(select('keela-host/src/lib.rs'), ['keela', 'keela-host'])

        self.assertEqual(
            select('keela-syntax/src/lib.rs'), ['keela', 'keela-syntax', 'keela-types'])

    def test_a_leaf_package_selects_only_itself(self):
        self.assertEqual(select('keela/src/main.rs'), ['keela'])

    def test_markdown_inside_a_crate_is_code(self):
        self.assertEqual(select('keela/src/guide.md'), ['keela'])

    def test_shared_files_select_every_package(self):
        for path in (
            'Cargo.lock',
            'Cargo.toml',
            '.github/workflows/main.yml',
            'keela-scripts/coverage.sh',
        ):
            with self.subTest(path=path):
                self.assertIsNone(select('ROADMAP.md', path))

    def test_a_directory_prefix_is_not_a_package(self):
        self.assertIsNone(changes.owner('keela-tools/src/main.rs', {'keela': 'keela'}))


class MainTests(unittest.TestCase):
    def test_without_a_base_every_package_runs(self):
        with mock.patch.dict('os.environ', {}, clear=True), \
                mock.patch('builtins.print') as printed:
            self.assertEqual(changes.main([]), 0)

        printed.assert_called_once_with('code=true\npackages=\ncargo=--workspace')

    def test_cargo_flags_follow_the_selection(self):
        self.assertEqual(changes.cargo(None), '--workspace')
        self.assertEqual(changes.cargo([]), '')
        self.assertEqual(changes.cargo(['keela', 'keela-host']), '-p keela -p keela-host')

    def test_local_changes_include_the_working_tree_and_new_files(self):
        replies = {
            ('merge-base', 'origin/main', 'HEAD'): ['fork'],
            ('diff', '--name-only', '--no-renames', 'fork'): ['keela-host/src/lib.rs'],
            ('ls-files', '--others', '--exclude-standard'): ['keela-syntax/src/new.rs'],
        }

        with mock.patch.object(changes, 'git', side_effect=lambda *call: replies[call]):
            self.assertEqual(
                changes.changes('origin/main', local=True),
                ['keela-host/src/lib.rs', 'keela-syntax/src/new.rs'],
            )

    def test_local_mode_needs_a_base(self):
        with mock.patch('builtins.print'):
            self.assertEqual(changes.main(['--local']), 2)

    def test_the_workspace_matches_its_members(self):
        members, dependencies = changes.workspace()

        self.assertEqual(members['keela-syntax'], 'keela-syntax')
        self.assertEqual(set(dependencies), set(members))

    def test_a_target_plugin_runs_the_recorded_setups(self):
        for path in (
                'keela-plugins/codex/src/write.rs',
                'keela-plugins/krabb/fixtures/family/home/Krabbfile'):
            with self.subTest(path=path):
                self.assertIn('keela', changes.select([path], *changes.workspace()))


if __name__ == '__main__':
    unittest.main()
