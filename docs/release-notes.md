# Quark 2.4.13 — Ludusavi tolérant au réseau

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Manifeste Ludusavi

`ludusavi wrap` et `ludusavi backup` reçoivent maintenant
`--try-manifest-update`. Quand Ludusavi ne peut pas joindre GitHub pour mettre à
jour son manifeste, il continue avec le manifeste en cache au lieu de quitter
avec le code 1 avant de lancer le jeu. La sauvegarde de secours ne démarre donc
plus pour une simple panne réseau.

## Erreurs de sauvegarde lisibles

La sauvegarde de secours capture stdout et stderr. En cas d'échec, le message
contient le statut et la première ligne d'erreur, tronquée à 200 caractères. La
sortie complète est écrite dans `~/.local/share/quark/ludusavi.log` à chaque
appel ; la sortie de `ludusavi wrap` reste dans le `session.log` du jeu.

## Vérifications

- `cargo test --locked` : 442 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 21 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 56 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.13 partout.
