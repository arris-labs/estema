#!/bin/sh
set -eu

repo_dir=$(cd "$(dirname "$0")/.." && pwd)
check_dir=$(mktemp -d)
trap 'rm -rf "$check_dir"' EXIT
trap 'exit 1' HUP INT TERM

cd "$repo_dir"
uv build --wheel --out-dir "$check_dir"
uv venv "$check_dir/venv"
uv pip install --python "$check_dir/venv/bin/python" "$check_dir"/*.whl pytest

# Execute the README example using the same installed wheel as pytest.
awk '
    /^```python$/ { example = 1; next }
    example && /^```$/ { exit }
    example { print }
' README.md > "$check_dir/example.py"
test -s "$check_dir/example.py"
cd "$check_dir"
venv/bin/python -IB example.py
venv/bin/python -IB -m pytest -p no:cacheprovider --import-mode=importlib "$repo_dir/tests/python" "$@"
