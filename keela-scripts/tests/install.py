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

        for name in ('keela', 'keela-runtime', *release.PLUGINS):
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
        plugins = self.bin / 'keela-plugins'

        for is_update in (False, True):
            # A plugin that a new version has no more goes away with the old one.
            if is_update:
                (plugins / 'keela-older').write_text('old', encoding='utf-8')

            result = self.install(SHELL='/bin/zsh')

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(f'Installed Keela {VERSION} in {self.bin}.', result.stdout)
            self.assertIn('Add this line to ~/.zshrc', result.stdout)
            self.assertEqual('keela target list' in result.stdout, is_update)

        self.assertEqual(
            sorted(file.name for file in self.bin.iterdir()),
            ['keela', 'keela-plugins', 'keela-runtime'])

        self.assertEqual(
            sorted(file.name for file in plugins.iterdir()), sorted(release.PLUGINS))

        self.assertTrue(all(os.access(file, os.X_OK) for file in plugins.iterdir()))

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
        self.assertEqual(len(list(self.bin.iterdir())), 3)

    def test_an_update_that_ends_in_the_middle_leaves_the_old_plugins(self):
        self.assertEqual(self.install().returncode, 0)

        plugins = self.bin / 'keela-plugins'

        # Only what was there before has it.
        (plugins / 'keela-older').write_text('old', encoding='utf-8')

        with (self.bin / 'keela-runtime').open('a', encoding='utf-8') as runtime:
            runtime.write('# old\n')

        tools = self.folder / 'tools'

        tools.mkdir()

        # Somebody who is in a hurry stops it again, while it puts everything back.
        (tools / 'rm').write_text(
            '#!/bin/sh\n/bin/rm "$@"\n'
            'case "$*" in *bin/keela-plugins) kill -TERM "$PPID" ;; esac\n',
            encoding='utf-8')

        (tools / 'rm').chmod(0o755)

        moves = {'plugins': '*/keela-plugins', 'runtime': '*/keela-runtime', 'keela': '*/keela'}
        ends = {'fails': 'exit 1', 'is stopped': 'kill -TERM "$PPID"; exit 1'}

        def interrupt(target, end):
            (tools / 'mv').write_text(
                '#!/bin/sh\nfor last; do :; done\n'
                f'case "$*:$last" in *.new\\ *:{target}) {end} ;; esac\n'
                'exec /bin/mv "$@"\n', encoding='utf-8')

            (tools / 'mv').chmod(0o755)

            result = self.install(PATH=f'{tools}{os.pathsep}{os.environ["PATH"]}')

            self.assertIn(result.returncode, (2, 130), result.stdout)

            self.assertEqual(
                sorted(file.name for file in self.bin.iterdir()),
                ['keela', 'keela-plugins', 'keela-runtime'])

        for what, target in moves.items():
            for how, end in ends.items():
                with self.subTest(what=what, how=how):
                    interrupt(target, end)

                    self.assertTrue((plugins / 'keela-older').is_file())
                    self.assertIn('# old', (self.bin / 'keela-runtime').read_text(encoding='utf-8'))

        # A full disk ends the copy of the old one in the middle.
        (tools / 'cp').write_text(
            '#!/bin/sh\nfor last; do :; done\n'
            'case "$last" in *.old) printf half > "$last"; exit 1 ;; esac\n'
            'exec /bin/cp "$@"\n', encoding='utf-8')

        (tools / 'cp').chmod(0o755)
        interrupt('nothing', 'exit 1')

        self.assertIn('# old', (self.bin / 'keela-runtime').read_text(encoding='utf-8'))

        (tools / 'cp').unlink()

        # The new Keela is there already, so the rest of it stays, too.
        interrupt('*/keela', '/bin/mv "$@"; kill -TERM "$PPID"; exit 0')

        self.assertFalse((plugins / 'keela-older').exists())
        self.assertNotIn('# old', (self.bin / 'keela-runtime').read_text(encoding='utf-8'))

    def test_parts_without_keela_belong_to_somebody_else(self):
        self.bin.mkdir(parents=True)

        for name in ('keela-runtime', 'keela-plugins'):
            with self.subTest(name=name):
                (self.bin / name).write_text('mine', encoding='utf-8')

                self.assert_refused(self.install(), 'has no Keela beside it')
                self.assertEqual((self.bin / name).read_text(encoding='utf-8'), 'mine')

                (self.bin / name).unlink()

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
