#!/usr/bin/env bash
# Installs a release of one system as a person would, builds a program with it, and runs that alone.
set -euo pipefail

if (($# != 1)) || [[ "$1" == '--help' || "$1" == '-h' ]]; then
    printf '%s\n' 'Usage: keela-scripts/drill.sh FOLDER' \
        "FOLDER holds what release.py archive made for this system."
    exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
release=$(cd "$1" && pwd -P)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

suffix=''

if [[ "${OS:-}" == Windows_NT ]]; then
    suffix=.exe
    release="/$(cygpath -m "$release")"
    KEELA_PREFIX=$(cygpath -w "$work/keela")
    export KEELA_PREFIX KEELA_KEEP_PATH=1

    # Every Windows has the first one, and people paste the command into either.
    install=(powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$root/install.ps1")")
    again=(pwsh -NoProfile -File "$(cygpath -w "$root/install.ps1")")
else
    export KEELA_PREFIX="$work/keela"
    install=(sh "$root/install.sh")
    again=("${install[@]}")
fi

export KEELA_RELEASE_BASE="file://$release"

"${install[@]}"

# The second time it replaces the first one.
"${again[@]}"

keela="$work/keela/bin/keela$suffix"
version=$(python3 "$root/keela-scripts/release.py" version 2>/dev/null ||
    python "$root/keela-scripts/release.py" version)

[[ "$("$keela" version | tr -d '\r')" == "keela $version" ]]

cd "$work"
cp "$root/keela-scripts/programs/hello.keela" hello.keela
"$keela" run hello.keela > expected
"$keela" build hello.keela

# It has to run where Keela is not installed.
rm -rf "$work/keela" hello.keela
"./hello$suffix" > actual
cmp expected actual

printf '[INFO] Keela %s installs, builds, and its program runs alone.\n' "$version"
