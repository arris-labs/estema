#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo build --locked --lib --target wasm32-unknown-unknown

smoke_dir=$(mktemp -d)
trap 'rm -rf "$smoke_dir"' EXIT
trap 'exit 1' HUP INT TERM
uv build --wheel --out-dir "$smoke_dir"
uv venv "$smoke_dir/venv"
uv pip install --python "$smoke_dir/venv/bin/python" --no-deps "$smoke_dir"/*.whl

# Execute the README example using only the installed package.
awk '
    /^```python$/ { example = 1; next }
    example && /^```$/ { exit }
    example { print }
' README.md > "$smoke_dir/example.py"
test -s "$smoke_dir/example.py"
(
    cd "$smoke_dir"
    venv/bin/python -I example.py
)
