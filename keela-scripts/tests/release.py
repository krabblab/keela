"""A release is complete, says what it holds, and starts only when somebody wants it."""

import importlib.util
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tarfile
import tempfile
import unittest
import zipfile


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location('release', ROOT / 'keela-scripts/release.py')
release = importlib.util.module_from_spec(SPEC)

SPEC.loader.exec_module(release)

VERSION = release.version()


class Folder(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()

        self.addCleanup(temporary.cleanup)

        self.folder = Path(temporary.name)

    def binaries(self, suffix=''):
        folder = self.folder / f'binaries{suffix}'

        folder.mkdir(exist_ok=True)

        for name in ('keela', 'keela-runtime', *release.PLUGINS):
            (folder / f'{name}{suffix}').write_text(f'{name} program', encoding='utf-8')

        return folder

    def archive_all(self):
        for system in release.SYSTEMS:
            suffix = '.exe' if system.startswith('windows') else ''

            release.archive(system, self.binaries(suffix), self.folder / 'systems' / system)

        return self.folder / 'systems'


class Archives(Folder):
    def test_a_unix_archive_holds_programs_that_can_run(self):
        output = self.folder / 'output'

        release.archive('linux-x86_64', self.binaries(), output)

        name = f'keela-v{VERSION}-linux-x86_64'

        with tarfile.open(output / f'{name}.tar.gz') as archive:
            modes = {entry.name: entry.mode for entry in archive}

        plugins = {f'{name}/keela-plugins/{plugin}': 0o755 for plugin in release.PLUGINS}

        self.assertEqual(modes, plugins | {
            f'{name}/keela': 0o755, f'{name}/keela-runtime': 0o755,
            f'{name}/LICENSE': 0o644, f'{name}/NOTICE': 0o644,
        })

        # `keela build --system` looks for this name.
        self.assertTrue((output / 'keela-runtime-linux-x86_64').is_file())

    def test_a_windows_archive_is_a_zip(self):
        output = self.folder / 'output'

        release.archive('windows-aarch64', self.binaries('.exe'), output)

        name = f'keela-v{VERSION}-windows-aarch64'

        with zipfile.ZipFile(output / f'{name}.zip') as archive:
            self.assertEqual(archive.namelist()[:3], [
                f'{name}/keela.exe', f'{name}/keela-runtime.exe',
                f'{name}/keela-plugins/{release.PLUGINS[0]}.exe'])

    def test_every_agent_with_a_page_has_its_plugin_in_a_release(self):
        pages = {page.stem for page in (ROOT / 'keela-handbook/targets').glob('*.md')}

        self.assertEqual(
            {f'keela-plugin-{name}' for name in pages - {'features'}}, set(release.PLUGINS))

    def test_a_release_without_a_plugin_is_refused(self):
        binaries = self.binaries()

        (binaries / 'keela-plugin-codex').unlink()

        with self.assertRaisesRegex(SystemExit, 'keela-plugin-codex is missing'):
            release.archive('linux-x86_64', binaries, self.folder / 'output')

        self.assertFalse((self.folder / 'output').exists())

    def test_the_same_programs_give_the_same_archive(self):
        for system, suffix in (('macos-aarch64', ''), ('windows-x86_64', '.exe')):
            sums = []

            for output in (self.folder / f'{system}-1', self.folder / f'{system}-2'):
                release.archive(system, self.binaries(suffix), output)
                sums.append((output / 'SHA256SUMS').read_text(encoding='utf-8'))

            self.assertEqual(*sums)

    def test_an_unknown_system_is_refused(self):
        with self.assertRaisesRegex(SystemExit, 'plan9-x86_64 is no system'):
            release.archive('plan9-x86_64', self.binaries(), self.folder / 'output')


class Collected(Folder):
    def test_a_release_has_every_file_and_installers_for_its_version(self):
        output = self.folder / 'release'

        release.collect(self.archive_all(), output)

        self.assertEqual(len(list(output.iterdir())), 2 * 6 + 2 + 1)
        self.assertIn(f"\nstamp='{VERSION}'\n", (output / 'install.sh').read_text('utf-8'))
        self.assertIn(f"\n$stamp = '{VERSION}'\n", (output / 'install.ps1').read_text('utf-8'))

        for line in (output / 'SHA256SUMS').read_text(encoding='utf-8').splitlines():
            expected, name = line.split('  ')

            self.assertEqual(release.checksum(output / name), expected)

    def test_a_release_without_one_system_is_refused(self):
        systems = self.archive_all()

        shutil.rmtree(systems / 'macos-x86_64')

        with self.assertRaisesRegex(SystemExit, 'macos-x86_64.tar.gz is missing'):
            release.collect(systems, self.folder / 'release')

    def test_a_file_that_changed_after_its_build_is_refused(self):
        systems = self.archive_all()

        (systems / 'linux-x86_64' / 'keela-runtime-linux-x86_64').write_text('other', 'utf-8')

        with self.assertRaisesRegex(SystemExit, 'is not the file that was built'):
            release.collect(systems, self.folder / 'release')


class Notes(unittest.TestCase):
    CHANGELOG = """# Changelog

## [Unreleased]

- Later.

## [0.2.0] - 2027-01-02

### Added

- This.

## [0.1.0] - 2027-01-01

- Before.

## [0.0.1]
"""

    def test_notes_are_the_section_of_the_version(self):
        self.assertEqual(
            release.notes('0.2.0', self.CHANGELOG, '2030-01-01'),
            '## keela@v0.2.0 | 2027-01-02\n\n### Added\n\n- This.\n')

    def test_a_version_that_the_changelog_does_not_explain_is_refused(self):
        with self.assertRaisesRegex(SystemExit, r'Name it `## \[0.3.0\] - 2030-01-01`'):
            release.notes('0.3.0', self.CHANGELOG, '2030-01-01')

        with self.assertRaisesRegex(SystemExit, 'says nothing about 0.0.1'):
            release.notes('0.0.1', self.CHANGELOG, '2030-01-01')


# Answers as GitHub would: the head of main, whether the version is released, and the runs of Main.
GH = """#!/bin/sh
case "$*" in
    *commits/main*) echo "$HEAD_OF_MAIN" ;;
    *matching-refs*) [ -z "$TAGGED" ] && echo 0 || echo 1 ;;
    *commits/v*) echo "$TAGGED" ;;
    *releases/tags/*) [ "$RELEASED" = yes ] || { echo 'gh: Not Found (HTTP 404)'; exit 1; } ;;
    'run list'*) echo "$RUNS" ;;
    *) exit 9 ;;
esac
"""


class Plan(Folder):
    def plan(self, **changes):
        tools = self.folder / 'tools'

        tools.mkdir()

        (tools / 'gh').write_text(GH, encoding='utf-8')
        (tools / 'gh').chmod(stat.S_IRWXU)

        environment = os.environ | {
            'PATH': f'{tools}{os.pathsep}{os.environ["PATH"]}', 'GH_REPO': 'krabblab/keela',
            'GITHUB_OUTPUT': str(self.folder / 'output'), 'EVENT': 'workflow_run',
            'COMMIT': 'a' * 40, 'GITHUB_SHA': 'a' * 40, 'HEAD_OF_MAIN': 'a' * 40,
            'PUBLISH': 'true', 'SWITCH': 'on', 'RELEASED': 'no', 'RUNS': '1', 'TAGGED': '',
        } | changes

        # The version of the workspace may not be in the changelog until it is released.
        root = self.folder / 'repository'

        (root / 'keela-scripts').mkdir(parents=True)

        for name in ('plan.sh', 'release.py'):
            shutil.copy(ROOT / 'keela-scripts' / name, root / 'keela-scripts')

        shutil.copy(ROOT / 'Cargo.toml', root)
        (root / 'CHANGELOG.md').write_text(f'## [{VERSION}]\n\n- New.\n', encoding='utf-8')

        result = subprocess.run(
            ['bash', str(root / 'keela-scripts/plan.sh')], cwd=self.folder, env=environment,
            stdout=subprocess.PIPE, text=True, check=True)

        output = (self.folder / 'output').read_text(encoding='utf-8')

        return output.splitlines()[1:], result.stdout

    def test_a_new_version_on_a_green_main_is_released(self):
        self.assertEqual(self.plan(TAGGED='a' * 40)[0], ['build=true', 'publish=true'])
        self.assertIn('- New.', (self.folder / 'release-notes.md').read_text(encoding='utf-8'))

    def test_a_run_by_hand_tries_everything_and_publishes_nothing(self):
        self.assertEqual(self.plan(PUBLISH='false')[0], ['build=true', 'publish=false'])

    def test_nothing_is_released_until_releases_are_switched_on(self):
        for switch in ('', 'off', 'true'):
            with self.subTest(switch=switch):
                self.setUp()

                decision, said = self.plan(SWITCH=switch)

                self.assertEqual(decision, ['build=false', 'publish=false'])
                self.assertIn('switched off', said)

    def test_nothing_is_released_without_a_reason(self):
        for changes, reason in (
                ({'RELEASED': 'yes'}, 'is released already'),
                ({'COMMIT': 'b' * 40}, 'Main moved past bbbbbbb'),
                ({'GITHUB_SHA': 'b' * 40}, 'Main moved past'),
                ({'TAGGED': 'b' * 40}, 'is on another commit'),
                ({'EVENT': 'workflow_dispatch', 'RUNS': '0'}, 'Main has not passed')):
            with self.subTest(reason=reason):
                self.setUp()

                decision, said = self.plan(**changes)

                self.assertEqual(decision, ['build=false', 'publish=false'])
                self.assertIn(reason, said)


if __name__ == '__main__':
    unittest.main()
