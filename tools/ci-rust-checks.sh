#!/usr/bin/env bash
# Contrôles Rust et interface communs aux workflows CI et release.
# À lancer après l'installation des dépendances système Tauri.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all --check
cargo fmt --manifest-path quark-tauri/Cargo.toml --check

cargo clippy --all-targets --all-features --locked -- -D warnings
cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings

cargo test --locked
cargo test --manifest-path quark-tauri/Cargo.toml --locked

for file in quark-tauri/ui/*.js; do
  node --check "$file"
done
node --test ui-tests/*.test.mjs
