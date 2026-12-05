#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
check_dir=$(mktemp -d)
trap 'rm -rf "$check_dir"' EXIT
trap 'exit 1' HUP INT TERM

target_dir=${CARGO_TARGET_DIR:-target}
wasm_target=wasm32-wasip1
cargo run --locked --example report_parity --target-dir "$target_dir" > "$check_dir/native.json"
cargo build --locked --example report_parity --target "$wasm_target" --target-dir "$target_dir"
wasmtime run "$target_dir/$wasm_target/debug/examples/report_parity.wasm" > "$check_dir/wasm.json"

for report in "$check_dir/native.json" "$check_dir/wasm.json"; do
    if [ ! -s "$report" ]; then
        printf 'The parity report %s is empty.\n' "${report##*/}" >&2
        exit 1
    fi
done

native_hash=$(sha256sum < "$check_dir/native.json")
wasm_hash=$(sha256sum < "$check_dir/wasm.json")
native_digest=${native_hash%% *}
wasm_digest=${wasm_hash%% *}
if [ "$native_digest" != "$wasm_digest" ]; then
    printf 'Native report SHA-256 %s differs from Wasm report SHA-256 %s.\n' "$native_digest" "$wasm_digest" >&2
    diff -u "$check_dir/native.json" "$check_dir/wasm.json" >&2 || :
    exit 1
fi

printf 'Native and Wasm report SHA-256 match (%s).\n' "$native_digest"
