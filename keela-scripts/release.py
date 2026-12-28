#!/usr/bin/env python3
"""Turn the binaries of each system into the files of a release.

release.py version
    Print the version of the workspace.

release.py plugins
    Print the name of each plugin that a release has, which is also its package.

release.py archive SYSTEM BINARIES OUTPUT
    Pack `keela`, `keela-runtime`, and every plugin from the folder BINARIES for SYSTEM, such as
    linux-x86_64, into OUTPUT. The runtime also goes there alone, so that a Keela on another
    system can build for this one. SHA256SUMS lists both.

release.py collect INPUT OUTPUT
    Gather the archives of all systems from the folders in INPUT, check them against their
    checksums, and add the installers, which then install exactly this version.

release.py notes FILE
    Write what the changelog says about this version into FILE.
"""

from datetime import datetime, timezone
import gzip
import hashlib
import io
from pathlib import Path
import re
import shutil
import sys
import tarfile
import tomllib
import zipfile


ROOT = Path(__file__).resolve().parents[1]

SYSTEMS = tuple(
    f'{system}-{processor}'
    for system in ('linux', 'macos', 'windows') for processor in ('x86_64', 'aarch64'))

# Each one sets up an agent, and has a page in keela-handbook/targets.
PLUGINS = (
    'keela-claude-code', 'keela-codex', 'keela-gemini-cli', 'keela-hermes', 'keela-krabb',
    'keela-openclaw', 'keela-opencode', 'keela-pi')

INSTALLERS = {'install.sh': "stamp=''", 'install.ps1': "$stamp = ''"}
VERSION = re.compile(r'[0-9]+\.[0-9]+\.[0-9]+(-rc\.[0-9]+)?')

# The same binaries always give the same archive. A zip file cannot hold an earlier year.
TIME = (1980, 1, 1, 0, 0, 0)


def fail(message):
    raise SystemExit(f'[ERROR] {message}')


def version(root=ROOT):
    found = tomllib.loads((root / 'Cargo.toml').read_text(encoding='utf-8'))
    found = found['workspace']['package']['version']

    if not VERSION.fullmatch(found):
        fail(f'{found} is no version for a release. Use one such as 0.1.0 or 0.1.0-rc.1.')

    return found


def checksum(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def write_checksums(folder):
    files = sorted(file for file in folder.iterdir() if file.name != 'SHA256SUMS')
    lines = [f'{checksum(file)}  {file.name}\n' for file in files]

    (folder / 'SHA256SUMS').write_text(''.join(lines), encoding='utf-8', newline='\n')


def write_tar(target, entries):
    packed = io.BytesIO()

    with tarfile.open(fileobj=packed, mode='w') as archive:
        for name, content, mode in entries:
            entry = tarfile.TarInfo(name)
            entry.size = len(content)
            entry.mode = mode

            archive.addfile(entry, io.BytesIO(content))

    target.write_bytes(gzip.compress(packed.getvalue(), mtime=0))


def write_zip(target, entries):
    with zipfile.ZipFile(target, 'w', zipfile.ZIP_DEFLATED) as archive:
        for name, content, _ in entries:
            entry = zipfile.ZipInfo(name, TIME)
            entry.compress_type = zipfile.ZIP_DEFLATED

            archive.writestr(entry, content)


def archive(system, binaries, output):
    if system not in SYSTEMS:
        fail(f'{system} is no system that Keela supports. Use one of {", ".join(SYSTEMS)}.')

    is_windows = system.startswith('windows')
    suffix = '.exe' if is_windows else ''
    folder = f'keela-v{version()}-{system}'

    programs = {name: f'{folder}/{name}{suffix}' for name in ('keela', 'keela-runtime')}

    programs |= {name: f'{folder}/keela-plugins/{name}{suffix}' for name in PLUGINS}

    missing = [name for name in programs if not (binaries / f'{name}{suffix}').is_file()]

    if missing:
        fail(f'{", ".join(missing)} is missing in {binaries}, so this is no complete release.')

    entries = [
        (place, (binaries / f'{name}{suffix}').read_bytes(), 0o755)
        for name, place in programs.items()]

    entries += [
        (f'{folder}/{name}', (ROOT / name).read_bytes(), 0o644) for name in ('LICENSE', 'NOTICE')]

    output.mkdir(parents=True, exist_ok=True)

    if is_windows:
        write_zip(output / f'{folder}.zip', entries)
    else:
        write_tar(output / f'{folder}.tar.gz', entries)

    shutil.copyfile(binaries / f'keela-runtime{suffix}', output / f'keela-runtime-{system}{suffix}')
    write_checksums(output)


def expected_files(number):
    for system in SYSTEMS:
        is_windows = system.startswith('windows')

        yield f'keela-v{number}-{system}{".zip" if is_windows else ".tar.gz"}'
        yield f'keela-runtime-{system}{".exe" if is_windows else ""}'


def collect(source, output, root=ROOT):
    number = version(root)
    listed = {}

    for sums in source.glob('*/SHA256SUMS'):
        for line in sums.read_text(encoding='utf-8').splitlines():
            expected, name = line.split('  ')
            listed[name] = (expected, sums.parent / name)

    output.mkdir(parents=True)

    for name in expected_files(number):
        if name not in listed:
            fail(f'{name} is missing, so this is no complete release.')

        expected, file = listed.pop(name)

        if checksum(file) != expected:
            fail(f'{name} is not the file that was built.')

        shutil.copyfile(file, output / name)

    if listed:
        fail(f'{", ".join(sorted(listed))} does not belong to version {number}.')

    for name, empty in INSTALLERS.items():
        text = (root / name).read_text(encoding='utf-8')

        if text.count(f'\n{empty}\n') != 1:
            fail(f'{name} has no place for its version.')

        stamped = text.replace(f'\n{empty}\n', f"\n{empty[:-2]}'{number}'\n")

        (output / name).write_text(stamped, encoding='utf-8', newline='\n')

    write_checksums(output)


def notes(number, changelog, today):
    """Return the part of CHANGELOG about NUMBER, under a headline with its date."""

    if '-' in number:
        return (
            f'Keela {number} is a pre-release for testing. The installers below install it, '
            'and those of the latest release do not.\n')

    heading = re.search(rf'^## \[{re.escape(number)}\](?: - (\S+))?\n', changelog, re.MULTILINE)

    if not heading:
        fail(f'CHANGELOG.md has no section for {number}. Name it `## [{number}] - {today}`.')

    body = re.split(r'^## ', changelog[heading.end():], maxsplit=1, flags=re.MULTILINE)[0].strip()

    if not body:
        fail(f'CHANGELOG.md says nothing about {number}.')

    return f'## keela@v{number} | {heading[1] or today}\n\n{body}\n'


def main(arguments):
    match arguments:
        case ['version']:
            print(version())

        case ['plugins']:
            print('\n'.join(PLUGINS))

        case ['archive', system, binaries, output]:
            archive(system, Path(binaries), Path(output))

        case ['collect', source, output]:
            collect(Path(source), Path(output))

        case ['notes', file]:
            changelog = (ROOT / 'CHANGELOG.md').read_text(encoding='utf-8')
            today = datetime.now(timezone.utc).strftime('%Y-%m-%d')

            Path(file).write_text(notes(version(), changelog, today), encoding='utf-8')

        case _:
            print(__doc__.strip(), file=sys.stderr)
            return 2

    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
