#!/usr/bin/env bash
set -euo pipefail

usage() {
    printf '%s\n' 'Usage: keela-scripts/coverage.sh [full|platform]'
    printf '%s\n' 'Test every package and fail when one covers too few of its lines: 80% with full'
    printf '%s\n' '(default), 60% with platform, for systems where some code cannot run.'
    printf '%s\n' 'KEELA_COVERAGE_PACKAGES limits the run, and KEELA_COVERAGE_BADGE names a file for'
    printf '%s\n' "the README badge of a full run."
}

profile=${1:-full}
selection=${KEELA_COVERAGE_PACKAGES:-}
badge=${KEELA_COVERAGE_BADGE:-}
cargo_command=${CARGO:-cargo}
repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

case "$profile" in
    full)
        threshold=80
        ;;

    platform)
        threshold=60
        ;;

    --help|-h)
        usage
        exit 0
        ;;

    *)
        usage >&2
        exit 2
        ;;
esac

# Every package is gated, so a new one cannot be forgotten in a list. Written to a variable
# first, because a failure inside a process substitution would pass as an empty workspace.
members=$("$cargo_command" metadata --format-version 1 --no-deps --locked | python3 -c '
import json
from pathlib import Path
import sys

def functions(file):
    # Examples in documentation comments are Keela code, which declares functions with fn too.
    lines = file.read_text(encoding="utf-8").splitlines()

    return any("fn " in line for line in lines if not line.lstrip().startswith("//"))


for package in json.load(sys.stdin)["packages"]:
    source = Path(package["manifest_path"]).parent / "src"
    code = any(functions(file) for file in source.rglob("*.rs"))
    print(package["name"], "code" if code else "empty")
')

packages=()

# Python ends lines with a carriage return on Windows.
while read -r package contents; do
    if [[ -n "$selection" && " $selection " != *" $package "* ]]; then
        continue
    fi

    # The coverage tool fails on a package that holds only documentation so far.
    if [[ "$contents" == empty ]]; then
        printf '[coverage] Skipping %s: it has no functions yet.\n' "$package"
        continue
    fi

    packages+=("$package")
done <<< "${members//$'\r'/}"

if ((${#packages[@]} == 0)); then
    printf '[coverage] No package to test.\n'
    exit 0
fi

# The badge stands for the whole workspace, so a partial or platform run never writes one.
if [[ -n "$badge" && (-n "$selection" || "$profile" != full) ]]; then
    printf '[coverage] Skipping the badge: only a full run of every package writes it.\n'
    badge=
fi

# The tests of the command line start the examples of the host and the target plugins, which are programs
# of other packages. Without them they would fail or leave themselves out, so they are built first.
prepare() {
    [[ "$1" == keela ]] || return 0

    local folder plugin

    # Bash does not stop at a failure in here, because the caller looks at the result.
    for plugin in keela-paper keela-desk keela-till keela-loom; do
        "$cargo_command" llvm-cov run --no-report --locked -p keela-host --bin "$plugin" \
            </dev/null >/dev/null || return 1
    done

    for folder in "$repo_root"/keela-plugins/*/fixtures; do
        plugin=keela-plugin-$(basename "$(dirname "$folder")")

        "$cargo_command" llvm-cov run --no-report --locked -p "$plugin" --bin "$plugin" \
            </dev/null >/dev/null || return 1
    done
}

export KEELA_NEEDS_PLUGIN=1

summaries=$(mktemp -d)
trap 'rm -rf "$summaries"' EXIT

printf '[coverage] Line threshold: %s%%.\n' "$threshold"
failures=()

for package in "${packages[@]}"; do
    printf '[coverage] %s\n' "$package"

    # Executables of other packages can hold outdated coverage maps for this one.
    if "$cargo_command" llvm-cov clean --workspace --locked \
        && prepare "$package" \
        && "$cargo_command" llvm-cov --no-clean --no-fail-fast --fail-under-lines "$threshold" \
            --locked -p "$package"; then
        # A badge that cannot be counted is dropped; it must never stop the gates themselves.
        if [[ -n "$badge" ]] && ! "$cargo_command" llvm-cov report --json --summary-only \
            --locked -p "$package" --output-path "$summaries/$package.json"; then
            printf '[coverage] Dropping the badge: %s has no summary.\n' "$package" >&2
            badge=
        fi
    else
        failures+=("$package")
        printf '[coverage] %s failed; continuing with the other packages.\n' "$package" >&2
    fi
done

if ((${#failures[@]} > 0)); then
    printf '[coverage] Failed: %s\n' "${failures[*]}" >&2
    exit 1
fi

printf '[coverage] All package tests and coverage gates passed.\n'

[[ -n "$badge" ]] || exit 0

python3 - "$badge" "$summaries"/*.json <<'PY'
import json
import sys

badge, *summaries = sys.argv[1:]
count = covered = 0

for summary in summaries:
    with open(summary, encoding='utf-8') as file:
        lines = json.load(file)['data'][0]['totals']['lines']

    count += lines['count']
    covered += lines['covered']

percent = 100 * covered / count if count else 0.0
colors = [(90, 'brightgreen'), (80, 'green'), (70, 'yellow'), (0, 'red')]
color = next(name for floor, name in colors if percent >= floor)
endpoint = {'schemaVersion': 1, 'label': 'Coverage', 'message': f'{percent:.1f}%', 'color': color}

with open(badge, 'w', encoding='utf-8') as file:
    json.dump(endpoint, file)
    file.write('\n')

print(f'[coverage] Workspace line coverage: {percent:.1f}% ({covered} of {count} lines).')
PY
