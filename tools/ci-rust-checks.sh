#!/usr/bin/env bash
# Contrôles Rust du cœur et de l'application native, communs à la CI.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all --check
cargo fmt --manifest-path quark-native/Cargo.toml --check

cargo clippy --all-targets --all-features --locked -- -D warnings
cargo clippy --manifest-path quark-native/Cargo.toml --all-targets --locked -- -D warnings

cargo test --locked
cargo test --manifest-path quark-native/Cargo.toml --locked
