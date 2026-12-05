#!/bin/sh
set -eu

if [ "$#" -lt 2 ]; then
    printf 'Usage: %s ARRIS_CHECKOUT LAMAN_CHECKOUT [PYTEST_ARGS...]\n' "$0" >&2
    exit 2
fi

check_source() (
    name=$1
    checkout=$2
    expected=$3
    if ! cd -P -- "$checkout"; then
        exit 1
    fi
    root=$(git rev-parse --show-toplevel)
    head=$(git rev-parse HEAD)
    if [ "$PWD" != "$root" ] || [ "$head" != "$expected" ]; then
        printf '%s checkout at %s must be at %s (found %s)\n' "$name" "$checkout" "$expected" "$head" >&2
        exit 1
    fi
    status=$(git status --porcelain --untracked-files=all)
    if [ -n "$status" ]; then
        printf '%s checkout at %s must be clean\n' "$name" "$checkout" >&2
        exit 1
    fi
    pwd -P
)

repo_dir=$(cd -P -- "$(dirname "$0")/.." && pwd -P)
ESTEMA_ARRIS_SOURCE=$(check_source Arris "$1" f13c1f8513e0f177adc7463d321636e7fc304951)
ESTEMA_LAMAN_SOURCE=$(check_source Laman "$2" 7daa51ddbd62d5e28ea6bacd3d2141ca54dabaed)
export ESTEMA_ARRIS_SOURCE ESTEMA_LAMAN_SOURCE
shift 2

check_dir=$(mktemp -d /tmp/estema-consumer-adapters.XXXXXX)
trap 'rm -rf "$check_dir"' EXIT
trap 'exit 1' HUP INT TERM
mkdir "$check_dir/wheels"

for project in "$repo_dir" "$ESTEMA_ARRIS_SOURCE/crates/arris-py" "$ESTEMA_LAMAN_SOURCE/crates/laman-py"; do
    (cd "$project" && uv build --wheel --out-dir "$check_dir/wheels")
done

cd "$check_dir"
uv venv venv
uv pip install --python venv/bin/python wheels/*.whl pytest
venv/bin/python -IB -c 'import arris, estema, laman'
venv/bin/python -IB -m pytest -p no:cacheprovider --import-mode=importlib "$repo_dir/tests/consumer" "$@"
