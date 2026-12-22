#!/usr/bin/env python3
"""Measure an executable that Keela packs, and fail when it is too large or slow to start.

footprint.py
    Build the runtime, pack the example program onto it, and measure the result on this
    machine: size, startup time, memory, and the time to compile and pack. Prints a
    Markdown table, also to $GITHUB_STEP_SUMMARY when it is set. Exits 1 when the
    program misbehaves or breaks a budget.
"""

import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]
SUFFIX = '.exe' if os.name == 'nt' else ''
RUNS = 50

# A script that a person runs by hand must feel instant, and a shared one must be quick to send.
SIZE_BUDGET = 10 * 1000 * 1000
STARTUP_BUDGET = 50


def cargo(*arguments):
    started = time.perf_counter()

    # With a target of its own, Cargo builds in another folder, and older files would be measured.
    environment = dict(os.environ)

    environment.pop('CARGO_BUILD_TARGET', None)

    subprocess.run(['cargo', *arguments, '--locked'], cwd=ROOT, check=True, env=environment)

    return time.perf_counter() - started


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


def unix_memory(executable):
    """The memory of EXECUTABLE in bytes, read while its first print waits on a full pipe.

    The peak that the system reports after a program ends counts from before it started, so it
    would show the memory of this script.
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

        kilobytes = subprocess.run(
            ['ps', '-o', 'rss=', '-p', str(process.pid)], check=True, stdout=subprocess.PIPE,
            text=True).stdout
    finally:
        process.kill()
        process.wait()
        os.close(reader)

    return int(kilobytes) * 1024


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

    # Windows tells the peak of a whole run, and the others the memory at the first print.
    memory = 'Memory, peak' if result['system'].startswith('Windows') else 'Memory'

    rows = [
        ('System', result['system']),
        ('Executable size', megabytes(result['size_bytes'] / 1e6)),
        ('Startup, median', f"{result['startup_ms']} ms"),
        ('Startup, slowest', f"{result['slowest_ms']} ms"),
        ('First start', f"{result['first_ms']} ms"),
        (memory, megabytes(result['memory_bytes'] / 1e6)),
        ('Compile and pack', f"{result['pack_ms']} ms"),
        ('Build of the runtime', f"{result['runtime_build_s']} s"),
    ]

    lines = ['| Measure | Result |', '| --- | --- |', *(f'| {a} | {b} |' for a, b in rows)]

    return '\n'.join(lines) + '\n'


def broken(result):
    problems = []

    if result['size_bytes'] >= SIZE_BUDGET:
        problems.append(f"{result['size_bytes']} bytes is over the {SIZE_BUDGET} byte budget.")

    if result['startup_ms'] >= STARTUP_BUDGET:
        problems.append(f"{result['startup_ms']} ms is over the {STARTUP_BUDGET} ms budget.")

    return problems


def main(arguments):
    if arguments[:1] in (['-h'], ['--help']):
        print(__doc__.strip())
        return 0

    if arguments:
        print(__doc__.strip(), file=sys.stderr)
        return 2

    # Alone, so that the compiler's features do not reach the runtime.
    seconds = cargo('build', '--profile', 'runtime', '-p', 'keela-host', '--bin', 'keela-runtime')

    cargo('build', '--release', '-p', 'keela-compiler', '--example', 'pack')

    target = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target'))
    runtime = target / 'runtime' / f'keela-runtime{SUFFIX}'
    packer = target / 'release' / 'examples' / f'pack{SUFFIX}'

    with tempfile.TemporaryDirectory() as directory:
        executable = Path(directory) / f'hello{SUFFIX}'

        packed = subprocess.run(
            [str(packer), str(runtime), str(executable)], check=True, stdout=subprocess.PIPE,
            text=True)

        result = {
            'system': f'{platform.system()} {platform.machine()}',
            'size_bytes': executable.stat().st_size,
            'pack_ms': round(int(packed.stdout) / 1000, 1),
            'runtime_build_s': round(seconds),
        } | measure(executable)

    print(table(result))

    summary = os.environ.get('GITHUB_STEP_SUMMARY')

    if summary:
        with open(summary, 'a', encoding='utf-8') as file:
            file.write(table(result))

    problems = broken(result)

    for problem in problems:
        print(problem, file=sys.stderr)

    return 1 if problems else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
