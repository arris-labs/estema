#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
    printf 'Usage: %s ARRIX_CHECKOUT\n' "$0" >&2
    exit 2
fi

revision=72b6d4495e48f9fbb0e2962377d05734237c109d
repo_dir=$(cd -P -- "$(dirname "$0")/.." && pwd -P)
source_dir=$(git -C "$1" rev-parse --show-toplevel)
if ! git -C "$source_dir" cat-file -e "$revision^{commit}" 2>/dev/null; then
    printf 'ArriX checkout at %s does not contain %s\n' "$source_dir" "$revision" >&2
    exit 1
fi

check_dir=$(mktemp -d "${TMPDIR:-/tmp}/estema-cycle-2-source.XXXXXX")
check_dir=$(cd -P -- "$check_dir" && pwd -P)
checkout=$check_dir/arrix
cleanup() {
    if [ -f "$checkout/.git" ]; then
        git -C "$source_dir" worktree remove --force "$checkout"
    fi
    rm -rf "$check_dir"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

git -C "$source_dir" worktree add --quiet --detach "$checkout" "$revision"
fixture=$repo_dir/tests/fixtures/consumer_gate.json
test_dir=$checkout/crates/arrix-doc/tests
mkdir -p "$test_dir/estema"
cp "$fixture" "$repo_dir/tests/consumer/cycle_2_source.rs" "$test_dir/estema/"
printf '\n#[path = "estema/cycle_2_source.rs"]\nmod cycle_2_source;\n' >> "$test_dir/core_pattern.rs"

CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$repo_dir/target/cycle-2-source}
case $CARGO_TARGET_DIR in
    /*) ;;
    *) CARGO_TARGET_DIR=$PWD/$CARGO_TARGET_DIR ;;
esac
ESTEMA_CYCLE_2_SOURCE_REVISION=$revision
ESTEMA_CYCLE_2_SOURCE_OUTPUT=$check_dir/source.json
export CARGO_TARGET_DIR ESTEMA_CYCLE_2_SOURCE_REVISION ESTEMA_CYCLE_2_SOURCE_OUTPUT
(cd "$checkout" && cargo test --locked -p arrix-doc --test core_pattern)

python3 - "$fixture" "$ESTEMA_CYCLE_2_SOURCE_OUTPUT" <<'PY'
import difflib
import hashlib
import json
from pathlib import Path
import sys

fixture, output = (Path(arg) for arg in sys.argv[1:])
expected = json.loads(fixture.read_text(encoding="utf-8"))["source"]
actual = json.loads(output.read_text(encoding="utf-8"))
if actual != expected:
    def lines(record):
        return json.dumps(record, indent=2, sort_keys=True).splitlines(keepends=True)

    sys.stderr.writelines(difflib.unified_diff(
        lines(expected), lines(actual), fromfile=str(fixture), tofile=str(output), lineterm="\n",
    ))
    sys.exit(1)

canonical = json.dumps(actual, sort_keys=True, separators=(",", ":")).encode("utf-8")
print(f"ArriX source recording matches {hashlib.sha256(canonical).hexdigest()}")
PY
