#!/usr/bin/env bash
# Decides whether a run of the Release workflow publishes the head of main, and says why not.
#
# It releases a version once: when no release has it yet, and Main passed for the head. As long as
# the repository variable KEELA_RELEASES is not `on`, nothing is ever released.
#
# Reads EVENT, COMMIT, GITHUB_SHA, PUBLISH, SWITCH, GH_REPO, and GH_TOKEN. Writes `version`, `build`, and
# `publish` to GITHUB_OUTPUT, and the notes of a release to release-notes.md.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
version=$(python3 -B "$root/keela-scripts/release.py" version)

decide() {
    printf '%s\n' "version=$version" "build=$1" "publish=$2" >> "$GITHUB_OUTPUT"
    printf '::notice title=%s::%s\n' "$3" "$4"
    exit 0
}

if [[ "$PUBLISH" != true ]]; then
    python3 -B "$root/keela-scripts/release.py" notes release-notes.md ||
        printf '%s\n' "::warning title=Changelog::It has to explain $version before that is released."

    decide true false 'Dry Run' "This builds and installs Keela $version, and publishes nothing."
fi

if [[ "$SWITCH" != on ]]; then
    decide false false 'No Release' \
        'Releases are switched off. The repository variable KEELA_RELEASES has to be "on" first.'
fi

head=$(gh api "repos/$GH_REPO/commits/main" --jq .sha)

# Every job of the run checks out GITHUB_SHA, which can be newer than what Main passed for.
if [[ "$COMMIT" != "$head" || "$GITHUB_SHA" != "$head" ]]; then
    decide false false 'No Release' "Main moved past ${COMMIT:0:7}. The run for its head decides."
fi

if answer=$(gh api "repos/$GH_REPO/releases/tags/v$version" --silent 2>&1); then
    decide false false 'No Release' "Keela $version is released already."
elif [[ "$answer" != *'HTTP 404'* ]]; then
    printf '%s\n' "$answer" >&2
    exit 1
fi

# GitHub would keep a tag that is there, and the release would show other source than it was built from.
tagged=$(gh api "repos/$GH_REPO/git/matching-refs/tags/v$version" \
    --jq "map(select(.ref == \"refs/tags/v$version\")) | length")

if [[ "$tagged" != 0 && "$(gh api "repos/$GH_REPO/commits/v$version" --jq .sha)" != "$head" ]]; then
    decide false false 'No Release' "The tag v$version is on another commit already."
fi

# A run that followed Main knows this already, and one by hand does not.
if [[ "$EVENT" == workflow_dispatch ]]; then
    passed=$(gh run list -R "$GH_REPO" --workflow main.yml --branch main --commit "$head" \
        --event push --status success --json databaseId --jq length)

    if [[ "$passed" == 0 ]]; then
        decide false false 'No Release' "Main has not passed for ${head:0:7}, the head of main."
    fi
fi

python3 -B "$root/keela-scripts/release.py" notes release-notes.md
decide true true 'Release' "Keela $version is new, so this run builds, tries, and publishes it."
