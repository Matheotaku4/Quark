#!/usr/bin/env bash
# Contrôles Rust du cœur et de l'application, communs à la CI :
# formatage, Clippy sans avertissement et tests.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all --check
cargo fmt --manifest-path quark/Cargo.toml --check

cargo clippy --all-targets --all-features --locked -- -D warnings
cargo clippy --manifest-path quark/Cargo.toml --all-targets --locked -- -D warnings

cargo test --locked
cargo test --manifest-path quark/Cargo.toml --locked
