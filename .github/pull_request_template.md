## Résumé

Décris le changement et le problème résolu.

## Vérifications

- [ ] `cargo fmt --all --check` et `cargo fmt --manifest-path quark-tauri/Cargo.toml --check`
- [ ] `cargo clippy --all-targets --locked -- -D warnings` (les deux crates)
- [ ] `cargo test --locked` et `cargo test --manifest-path quark-tauri/Cargo.toml --locked`
- [ ] `node --test ui-tests/*.test.mjs`
- [ ] `./tools/check-version.sh`
- [ ] L'interface 2.1.1 est inchangée, ou les captures avant/après sont dans `docs/verification/`.

## Notes

Mentionne les migrations de configuration, les nouveaux réglages et les risques.
