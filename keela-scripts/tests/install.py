"""The installer for Linux and macOS takes only what was released, and never leaves half of it."""

import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location('release', ROOT / 'keela-scripts/release.py')
release = importlib.util.module_from_spec(SPEC)

SPEC.loader.exec_module(release)

VERSION = release.version()


@unittest.skipIf(os.name == 'nt', 'install.ps1 installs Keela on Windows')
class Install(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()

        self.addCleanup(temporary.cleanup)

        self.folder = Path(temporary.name)
        self.bin = self.folder / 'a home' / 'bin'
        self.files = self.folder / 'release'

        binaries = self.folder / 'binaries'

        binaries.mkdir()

        for name in ('keela', 'keela-runtime'):
            (binaries / name).write_text(f'#!/bin/sh\necho "keela {VERSION}"\n', encoding='utf-8')

        # This machine is one of these.
        for system in ('linux-x86_64', 'linux-aarch64', 'macos-x86_64', 'macos-aarch64'):
            release.archive(system, binaries, self.files)

    def install(self, *arguments, script=ROOT / 'install.sh', **environment):
        kept = {name: value for name, value in os.environ.items() if not name.startswith('KEELA_')}

        return subprocess.run(
            ['sh', str(script), *arguments], stdin=subprocess.DEVNULL, text=True,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False,
            env=kept | {
                'KEELA_RELEASE_BASE': self.files.as_uri(), 'KEELA_PREFIX': str(self.bin.parent),
                'TMPDIR': str(self.folder),
            } | environment)

    def assert_refused(self, result, reason):
        self.assertEqual(result.returncode, 2, result.stdout)
        self.assertIn(reason, result.stderr)

    def test_the_latest_release_is_installed_and_can_replace_itself(self):
        for _ in range(2):
            result = self.install(SHELL='/bin/zsh')

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(f'Installed Keela {VERSION} in {self.bin}.', result.stdout)
            self.assertIn('Add this line to ~/.zshrc', result.stdout)

        self.assertEqual(
            sorted(file.name for file in self.bin.iterdir()), ['keela', 'keela-runtime'])

        answer = subprocess.run(
            [str(self.bin / 'keela')], stdout=subprocess.PIPE, text=True, check=True)

        self.assertEqual(answer.stdout, f'keela {VERSION}\n')

        # Nothing stays in the folder for temporary files.
        self.assertEqual(
            sorted(file.name for file in self.folder.iterdir()), ['a home', 'binaries', 'release'])

    def test_a_folder_that_shells_know_needs_no_advice(self):
        result = self.install(PATH=f'{self.bin}{os.pathsep}{os.environ["PATH"]}')

        self.assertNotIn('Add this line', result.stdout)

    def test_a_file_that_was_changed_is_not_installed(self):
        for file in self.files.glob('*.tar.gz'):
            file.write_bytes(file.read_bytes() + b'more')

        self.assert_refused(self.install(), 'is not the file that was released')
        self.assertFalse(self.bin.exists())

    def test_another_program_with_the_same_name_stays(self):
        self.bin.mkdir(parents=True)

        other = self.bin / 'keela'

        other.write_text('#!/bin/sh\necho "something else"\n', encoding='utf-8')
        other.chmod(0o755)

        self.assert_refused(self.install(), 'does not answer as Keela')
        self.assertIn('something else', other.read_text(encoding='utf-8'))

    @unittest.skipIf(os.name != 'nt' and os.geteuid() == 0, 'nothing stops root')
    def test_a_folder_that_cannot_be_written_to_keeps_what_it_has(self):
        self.assertEqual(self.install().returncode, 0)

        before = (self.bin / 'keela').stat().st_ino

        self.bin.chmod(0o500)
        self.addCleanup(self.bin.chmod, 0o700)

        self.assert_refused(self.install(), 'Cannot write to')
        self.assertEqual((self.bin / 'keela').stat().st_ino, before)
        self.assertEqual(len(list(self.bin.iterdir())), 2)

    def test_a_runtime_without_keela_belongs_to_somebody_else(self):
        self.bin.mkdir(parents=True)
        (self.bin / 'keela-runtime').write_text('mine', encoding='utf-8')

        self.assert_refused(self.install(), 'has no Keela beside it')
        self.assertEqual((self.bin / 'keela-runtime').read_text(encoding='utf-8'), 'mine')

    def test_a_folder_that_moves_with_the_shell_is_refused(self):
        self.assert_refused(self.install(KEELA_PREFIX='here'), 'has to be a full path')

    def test_a_version_that_is_none_or_not_there_is_refused(self):
        for version in ('latest', '1.0', '1.0.0/../..', '1.0.0\n2.0.0'):
            with self.subTest(version=version):
                self.assert_refused(self.install(KEELA_VERSION=version), 'is no version of Keela')

        self.assert_refused(
            self.install(KEELA_VERSION='99.0.0'), 'This release has no keela-v99.0.0')

        self.assert_refused(
            self.install(KEELA_RELEASE_BASE=(self.folder / 'nowhere').as_uri()),
            'Check the connection')

        self.assert_refused(
            self.install(KEELA_RELEASE_BASE='http://example.com'), 'must begin with https://')

    def test_half_a_script_does_nothing(self):
        whole = (ROOT / 'install.sh').read_text(encoding='utf-8')
        half = self.folder / 'half.sh'

        half.write_text(whole[:whole.index('\nmain "$@"')], encoding='utf-8')

        self.assertEqual(self.install(script=half).stdout, '')
        self.assertFalse(self.bin.exists())


if __name__ == '__main__':
    unittest.main()
