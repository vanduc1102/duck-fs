#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ -z "${RUSTFLAGS:-}" ]]; then
  export RUSTFLAGS="--deny warnings"
fi

echo "==> Formatting check"
cargo fmt --all --check

echo "==> Clippy"
cargo clippy --locked --all --all-targets --all-features -- -D warnings

echo "==> Tests"
cargo test --locked --all --all-features

echo "All checks passed."
