#!/usr/bin/env python3
"""Measure an executable that Keela packs, and fail when it is too large or slow to start.

footprint.py [--record FILE]
    Build Keela and its runtime, let `keela build` make an executable from an example, and
    measure it on this machine: size, startup time, memory, and the time to build it. Prints a
    Markdown table, also to $GITHUB_STEP_SUMMARY when it is set. Exits 1 when the
    program misbehaves or breaks a budget. With --record, FILE gets the result as one line
    of footprint.csv, which the branch `measurements` keeps for the runs on main.
"""

import csv
from datetime import datetime, timezone
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]
PROGRAM = ROOT / 'keela-scripts' / 'programs' / 'hello.keela'

# It uses every part of the language, so it stands for a long program.
LONG_PROGRAM = ROOT / 'keela-host' / 'tests' / 'programs' / 'everything.keela'
SUFFIX = '.exe' if os.name == 'nt' else ''
RUNS = 50
BUILDS = 10

# A script that a person runs by hand must feel instant, and a shared one must be quick to send.
# The limits leave room for shared machines, which are several times slower than a new one.
BUDGETS = (
    ('size_bytes', 10_000_000, 'bytes of the executable'),
    ('startup_ms', 50, 'ms to start'),
    ('memory_bytes', 20_000_000, 'bytes of memory'),
    ('build_ms', 500, 'ms to build one line'),
    ('long_build_ms', 2_000, 'ms to build a long program'),
)


def cargo(*arguments):
    started = time.perf_counter()

    # With a target of its own, Cargo builds in another folder, and older files would be measured.
    environment = dict(os.environ)

    environment.pop('CARGO_BUILD_TARGET', None)

    subprocess.run(['cargo', *arguments, '--locked'], cwd=ROOT, check=True, env=environment)

    return time.perf_counter() - started


def build(keela, program, executable):
    """Build PROGRAM with KEELA into EXECUTABLE a few times, and return the median time in ms."""

    times = []

    for _ in range(BUILDS):
        started = time.perf_counter()

        subprocess.run(
            [str(keela), 'build', str(program), '--output', str(executable)], check=True,
            stdout=subprocess.DEVNULL)

        times.append((time.perf_counter() - started) * 1000)

    return round(statistics.median(times), 1)


def windows_peak(process):
    import ctypes
    from ctypes import wintypes

    class Counters(ctypes.Structure):
        _fields_ = [('size', wintypes.DWORD), ('faults', wintypes.DWORD)] + [
            (name, ctypes.c_size_t) for name in (
                'peak', 'current', 'paged_peak', 'paged', 'other_peak', 'other',
                'pagefile', 'pagefile_peak')
        ]

    counters = Counters(size=ctypes.sizeof(Counters))
    query = ctypes.WinDLL('psapi').GetProcessMemoryInfo
    query.argtypes = [wintypes.HANDLE, ctypes.POINTER(Counters), wintypes.DWORD]

    if not query(int(process._handle), ctypes.byref(counters), counters.size):
        return None

    return counters.peak


def run(executable):
    """Run EXECUTABLE without any environment, and return its time in ms.

    Also returns its peak memory in bytes on Windows, and None elsewhere.
    """

    # Windows programs cannot start without SystemRoot.
    environment = {key: os.environ[key] for key in ('SystemRoot',) if key in os.environ}

    started = time.perf_counter()

    process = subprocess.Popen(
        [str(executable)], env=environment, stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    try:
        output, errors = process.communicate(timeout=60)
    except subprocess.TimeoutExpired:
        process.kill()
        raise

    elapsed = (time.perf_counter() - started) * 1000

    if process.returncode != 0 or output != b'Hello from Keela.\n':
        raise SystemExit(f'The program failed ({process.returncode}): {output + errors}')

    return elapsed, windows_peak(process) if os.name == 'nt' else None


def linux_peak(process):
    with open(f'/proc/{process.pid}/status', encoding='utf-8') as status:
        for line in status:
            if line.startswith('VmHWM:'):
                return int(line.split()[1]) * 1024

    raise SystemExit('Linux told no peak of the memory.')


def macos_memory(process):
    kilobytes = subprocess.run(
        ['ps', '-o', 'rss=', '-p', str(process.pid)], check=True, stdout=subprocess.PIPE,
        text=True).stdout

    return int(kilobytes) * 1024


def unix_memory(executable):
    """The memory of EXECUTABLE in bytes, read while its first print waits on a full pipe.

    The peak that the system reports after a program ends counts from before it started, so it
    would show the memory of this script. The example does nothing after that print, so what it
    held until then is its peak.
    """

    reader, writer = os.pipe()

    os.set_blocking(writer, False)

    try:
        while True:
            os.write(writer, bytes(1024))
    except BlockingIOError:
        pass

    os.set_blocking(writer, True)

    process = subprocess.Popen([str(executable)], stdout=writer)

    os.close(writer)

    try:
        time.sleep(0.5)

        if process.poll() is not None:
            raise SystemExit('The program ended before its memory could be read.')

        return linux_peak(process) if sys.platform == 'linux' else macos_memory(process)
    finally:
        process.kill()
        process.wait()
        os.close(reader)


def measure(executable):
    # The first start also waits for the disk and, on some systems, a malware scan.
    first, memory = run(executable)
    times = [run(executable)[0] for _ in range(RUNS)]

    return {
        'first_ms': round(first, 1),
        'startup_ms': round(statistics.median(times), 1),
        'slowest_ms': round(max(times), 1),
        'memory_bytes': memory or unix_memory(executable),
    }


def table(result):
    megabytes = '{:.1f} MB'.format

    rows = [
        ('System', result['system']),
        ('Executable size', megabytes(result['size_bytes'] / 1e6)),
        ('Startup, median', f"{result['startup_ms']} ms"),
        ('Startup, slowest', f"{result['slowest_ms']} ms"),
        ('First start', f"{result['first_ms']} ms"),
        ('Memory, peak', megabytes(result['memory_bytes'] / 1e6)),
        ('Build of one line', f"{result['build_ms']} ms"),
        ('Build of a long program', f"{result['long_build_ms']} ms"),
        ('Build of the runtime', f"{result['runtime_build_s']} s"),
    ]

    lines = ['| Measure | Result |', '| --- | --- |', *(f'| {a} | {b} |' for a, b in rows)]

    return '\n'.join(lines) + '\n'


COLUMNS = (
    'system', 'size_bytes', 'startup_ms', 'memory_bytes', 'build_ms', 'long_build_ms',
)


def record(result, file):
    """Write RESULT into FILE as one line, after the time and the commit."""

    now = datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
    commit = os.environ.get('GITHUB_SHA', '')[:12]

    with open(file, 'w', encoding='utf-8', newline='') as lines:
        csv.writer(lines, lineterminator='\n').writerow(
            [now, commit, *(result[column] for column in COLUMNS)])


def broken(result):
    return [
        f'{result[measure]} {what} is over the budget of {budget}.'
        for measure, budget, what in BUDGETS
        if result[measure] >= budget
    ]


def main(arguments):
    if arguments[:1] in (['-h'], ['--help']):
        print(__doc__.strip())
        return 0

    if arguments and (len(arguments) != 2 or arguments[0] != '--record'):
        print(__doc__.strip(), file=sys.stderr)
        return 2

    # Alone, so that the compiler's features do not reach the runtime.
    seconds = cargo('build', '--profile', 'runtime', '-p', 'keela-host', '--bin', 'keela-runtime')

    cargo('build', '--release', '-p', 'keela', '--bin', 'keela')

    target = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target'))

    with tempfile.TemporaryDirectory() as directory:
        # Keela looks for its runtime beside itself.
        keela = Path(directory) / f'keela{SUFFIX}'
        executable = Path(directory) / f'hello{SUFFIX}'

        shutil.copy(target / 'release' / keela.name, keela)
        shutil.copy(target / 'runtime' / f'keela-runtime{SUFFIX}', directory)

        long_ms = build(keela, LONG_PROGRAM, Path(directory) / f'long{SUFFIX}')
        build_ms = build(keela, PROGRAM, executable)

        result = {
            'system': f'{platform.system()} {platform.machine()}',
            'size_bytes': executable.stat().st_size,
            'build_ms': build_ms,
            'long_build_ms': long_ms,
            'runtime_build_s': round(seconds),
        } | measure(executable)

    print(table(result))

    summary = os.environ.get('GITHUB_STEP_SUMMARY')

    if summary:
        with open(summary, 'a', encoding='utf-8') as file:
            file.write(table(result))

    if arguments:
        record(result, arguments[1])

    problems = broken(result)

    for problem in problems:
        print(problem, file=sys.stderr)

    return 1 if problems else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
