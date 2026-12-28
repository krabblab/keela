"""Coverage gates cover every package and preserve genuine failures."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / 'coverage.sh'

# A cargo that lists three packages, one without functions, and reports 9 of 10 lines covered.
CARGO = '''#!/usr/bin/env bash
if [[ "$1" == metadata ]]; then
    cat metadata.json
    exit 0
fi
printf '%s\\n' "$*" >> calls
if [[ -n "$FAIL" && "$*" == *"$FAIL"* ]]; then
    exit 1
fi
while (( $# )); do
    if [[ "$1" == --output-path ]]; then
        printf '{"data":[{"totals":{"lines":{"count":10,"covered":9}}}]}' > "$2"
    fi
    shift
done
'''


class Coverage(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory(prefix='keela coverage ')

        self.addCleanup(directory.cleanup)

        self.root = Path(directory.name)
        cargo = self.root / 'cargo fixture'

        cargo.write_text(CARGO)
        cargo.chmod(0o700)

        packages = []

        # The last one holds only a Keela example in its documentation, which is not Rust code.
        sources = {'one': 'fn a() {}', 'two': 'fn b() {}', 'docs': '//! fn main() {}'}

        for name, code in sources.items():
            source = self.root / name / 'src'

            source.mkdir(parents=True)
            (source / 'lib.rs').write_text(code)

            packages.append({'name': name, 'manifest_path': str(source.parent / 'Cargo.toml')})

        (self.root / 'metadata.json').write_text(json.dumps({'packages': packages}))

        self.badge = self.root / 'coverage.json'
        self.env = dict(os.environ, CARGO=str(cargo), FAIL='')

        self.env.pop('KEELA_COVERAGE_PACKAGES', None)

    def add(self, name):
        source = self.root / name / 'src'

        source.mkdir(parents=True)
        (source / 'lib.rs').write_text('fn a() {}')

        listed = self.root / 'metadata.json'
        packages = json.loads(listed.read_text())['packages']

        packages.append({'name': name, 'manifest_path': str(source.parent / 'Cargo.toml')})
        listed.write_text(json.dumps({'packages': packages}))

    def gate(self, *arguments, **env):
        return subprocess.run(
            ['bash', str(SCRIPT), *arguments], cwd=self.root, env=self.env | env,
            capture_output=True, text=True, timeout=60)

    def gated(self):
        calls = self.root / 'calls'
        lines = calls.read_text().splitlines() if calls.exists() else []

        return [line for line in lines if '--fail-under-lines' in line]

    def test_every_package_with_code_is_gated_at_the_profile_threshold(self):
        for profile, threshold in (('full', 80), ('platform', 60)):
            with self.subTest(profile=profile):
                (self.root / 'calls').unlink(missing_ok=True)

                result = self.gate(profile)

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn('Skipping docs: it has no functions yet.', result.stdout)

                self.assertEqual(self.gated(), [
                    'llvm-cov --no-clean --no-fail-fast '
                    f'--fail-under-lines {threshold} --locked -p {name}'
                    for name in ('one', 'two')
                ])

    def test_one_failure_fails_the_gate_after_the_other_packages_ran(self):
        result = self.gate(FAIL='-p one', KEELA_COVERAGE_BADGE=str(self.badge))

        self.assertEqual(result.returncode, 1)
        self.assertIn('Failed: one\n', result.stderr)
        self.assertEqual(len(self.gated()), 2)
        self.assertNotIn('gates passed', result.stdout)
        self.assertFalse(self.badge.exists())

    def test_a_failed_cleanup_never_accepts_a_report(self):
        result = self.gate(FAIL='llvm-cov clean')

        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.gated(), [])

    def test_the_command_line_is_tested_with_every_plugin(self):
        self.add('keela')

        result = self.gate(KEELA_COVERAGE_PACKAGES='one keela')

        self.assertEqual(result.returncode, 0, result.stderr)

        calls = (self.root / 'calls').read_text().splitlines()
        built = [index for index, call in enumerate(calls) if 'llvm-cov run' in call]
        plugins = [calls[index].rsplit(' ', 1)[-1] for index in built]

        self.assertEqual(
            plugins, [
                'keela-paper', 'keela-desk', 'keela-till', 'keela-loom',
                'keela-plugin-claude-code', 'keela-plugin-codex', 'keela-plugin-gemini-cli',
                'keela-plugin-hermes', 'keela-plugin-krabb', 'keela-plugin-openclaw',
                'keela-plugin-opencode', 'keela-plugin-pi'
            ])

        # After the cleanup, which would take them away, and before the tests.
        self.assertIn('llvm-cov clean', calls[built[0] - 1])
        self.assertIn('--fail-under-lines 80 --locked -p keela', calls[built[-1] + 1])

        for plugin in ('keela-paper', 'keela-plugin-claude-code'):
            with self.subTest(plugin=plugin):
                self.assertEqual(self.gate(FAIL=f'--bin {plugin}').returncode, 1)

    def test_a_workspace_that_cannot_be_read_fails_the_gate(self):
        (self.root / 'metadata.json').write_text('')

        self.assertNotEqual(self.gate().returncode, 0)

    def test_a_selection_gates_only_its_packages_and_writes_no_badge(self):
        result = self.gate(KEELA_COVERAGE_PACKAGES='two docs', KEELA_COVERAGE_BADGE=str(self.badge))

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(self.gated()), 1)
        self.assertIn('-p two', self.gated()[0])
        self.assertFalse(self.badge.exists())

    def test_a_full_run_writes_the_badge(self):
        result = self.gate(KEELA_COVERAGE_BADGE=str(self.badge))

        self.assertEqual(result.returncode, 0, result.stderr)

        self.assertEqual(json.loads(self.badge.read_text()), {
            'schemaVersion': 1, 'label': 'Coverage', 'message': '90.0%', 'color': 'brightgreen'})

    def test_a_missing_summary_drops_the_badge_and_keeps_the_gates(self):
        result = self.gate(FAIL='llvm-cov report', KEELA_COVERAGE_BADGE=str(self.badge))

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(self.gated()), 2)
        self.assertFalse(self.badge.exists())

    def test_an_unknown_profile_is_a_usage_error(self):
        self.assertEqual(self.gate('half').returncode, 2)


if __name__ == '__main__':
    unittest.main()
