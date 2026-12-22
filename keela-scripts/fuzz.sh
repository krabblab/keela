#!/usr/bin/env bash
set -euo pipefail

usage() {
    printf '%s\n' 'Usage: keela-scripts/fuzz.sh [SECONDS] [SEED]'
    printf '%s\n' 'Search for source that breaks Keela, for 60 seconds unless told otherwise. It starts'
    printf '%s\n' 'from the seeds and from every example in the handbook. An input that breaks something'
    printf '%s\n' 'is saved in keela-fuzz/artifacts: move it to keela-fuzz/seeds, where every test run'
    printf '%s\n' 'reads it, together with its fix.'
}

case "${1:-}" in
    --help|-h)
        usage
        exit 0
        ;;
esac

seconds=${1:-60}
seed=${2:-1}
root=$(cd "$(dirname "$0")/.." && pwd)
corpus=${KEELA_FUZZ_CORPUS:-$root/keela-fuzz/corpus/source}
examples=$(mktemp -d)

trap 'rm -rf "$examples"' EXIT

# Examples are what the language looks like, so a search from them gets deep quickly.
python3 -B - "$root/keela-handbook" "$examples" <<'PYTHON'
import re
import sys
from pathlib import Path

handbook, target = map(Path, sys.argv[1:])
fence = re.compile(r"^```keela([^\n]*)\n(.*?)^```", re.MULTILINE | re.DOTALL)

for page in handbook.rglob("*.md"):
    for index, match in enumerate(fence.finditer(page.read_text(encoding="utf-8"))):
        info, text = match.groups()

        if "statements" in info:
            text = f"fn main() {{\n{text}}}\n"

        (target / f"{page.stem}-{index}.keela").write_text(text, encoding="utf-8")
PYTHON

mkdir -p "$corpus"

# The versions Keela ships with are the ones to search.
cp "$root/Cargo.lock" "$root/keela-fuzz/Cargo.lock"
cd "$root"

"${CARGO:-cargo}" fuzz run --fuzz-dir keela-fuzz --sanitizer none source \
    "$corpus" keela-fuzz/seeds "$examples" -- \
    -seed="$seed" -max_total_time="$seconds" -max_len=4096 -timeout=20
