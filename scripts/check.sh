#!/usr/bin/env bash
# Every check for this project: the panel's tests and the Rust tests. Exit 0 only if all pass.
cd "$(dirname "$0")/.." || exit 1
fail=()
run() { echo "== $*"; "$@" || fail+=("$*"); }

[ -d node_modules ] || run npm ci
run npm test
run cargo test -q --locked --manifest-path src-tauri/Cargo.toml

if [ ${#fail[@]} -gt 0 ]; then printf 'FAILED: %s\n' "${fail[@]}"; exit 1; fi
echo "All checks passed"
