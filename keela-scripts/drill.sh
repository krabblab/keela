#!/usr/bin/env bash
# Installs a release of one system as a person would, adds each plugin that comes with it, builds a program,
# and runs that alone.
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
    # A new Windows refuses scripts from files, so people paste the command, which then runs like this.
    pasted=(powershell -NoProfile -ExecutionPolicy Restricted -Command
        "Get-Content -Raw -LiteralPath '$(cygpath -w "$root/install.ps1")' | iex")
    again=(pwsh -NoProfile -File "$(cygpath -w "$root/install.ps1")")
else
    export KEELA_PREFIX="$work/keela"
    install=(sh "$root/install.sh")
    again=("${install[@]}")
    pasted=(sh -c "sh < '$root/install.sh'")
fi

# Runs the installer where it has to refuse for this reason, and nothing may change.
refuses() {
    local status=0 said

    said=$("${install[@]}" 2>&1) || status=$?

    if [[ "$status" != 2 || "$said" != *"$1"* ]]; then
        printf '[ERROR] It ended with %s instead of a refusal: %s\n' "$status" "$said" >&2
        exit 1
    fi
}

# A file that changed on its way.
cp -R "$1" "$work/changed"

for archive in "$work"/changed/keela-v*; do
    printf 'more' >> "$archive"
done

changed="$work/changed"
[[ -z "$suffix" ]] || changed="/$(cygpath -m "$changed")"

export KEELA_RELEASE_BASE="file://$changed"
refuses 'is not the file that was released'
[[ ! -e "$work/keela" ]]

export KEELA_RELEASE_BASE="file://$release"

# Another program with the same name.
mkdir -p "$work/keela/bin"
cp "$(command -v "whoami$suffix")" "$work/keela/bin/keela$suffix"
refuses 'does not answer as Keela'
cmp "$(command -v "whoami$suffix")" "$work/keela/bin/keela$suffix"
rm -r "$work/keela"

"${install[@]}"

# After the first time it replaces what is there.
"${again[@]}"
"${pasted[@]}"

keela="$work/keela/bin/keela$suffix"
version=$(python3 "$root/keela-scripts/release.py" version 2>/dev/null ||
    python "$root/keela-scripts/release.py" version)

[[ "$("$keela" version | tr -d '\r')" == "keela $version" ]]

# Its plugins answer from where they were installed. What they are kept in belongs to the drill alone.
export HOME="$work/home" XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache"
[[ -z "$suffix" ]] || LOCALAPPDATA=$(cygpath -w "$work/data")
export LOCALAPPDATA="${LOCALAPPDATA:-}"
mkdir -p "$HOME" "$work/data"

plugins=("$work/keela/bin/keela-plugins/"*)
[[ "${#plugins[@]}" -gt 0 && -f "${plugins[0]}" ]]

for plugin in "${plugins[@]}"; do
    name=$(basename "$plugin" "$suffix")
    name=${name#keela-plugin-}
    "$keela" target add "${name//-/_}" --allow
done

listed=$("$keela" target list)

if [[ "$listed" == *'Keela comes with'* || "$listed" == *'another version'* ]]; then
    printf '[ERROR] Not every plugin was installed: %s\n' "$listed" >&2
    exit 1
fi

cd "$work"
cp "$root/keela-scripts/programs/hello.keela" hello.keela
"$keela" run hello.keela > expected
"$keela" build hello.keela

# It has to run where Keela is not installed.
rm -rf "$work/keela" hello.keela
"./hello$suffix" > actual
cmp expected actual

printf '[INFO] Keela %s installs, builds, and its program runs alone.\n' "$version"
