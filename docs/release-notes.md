# Quark 2.4.12 — archives Proton et mises à jour automatiques

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Archives CachyOS et GE-Proton

Le téléchargement GitHub était enregistré sous le nom `archive`, sans extension.
`unpack` choisissait le format d'après le nom et répondait « format d'archive non
pris en charge ». Le format est maintenant détecté par signature : `tar.xz`,
`tar.gz`, `zip` et `tar` fonctionnent même sans extension. Les tests couvrent les
deux archives Proton sans extension.

## Mise à jour automatique au démarrage

Quark vérifie les builds Proton installés au lancement :

- CachyOS et GE-Proton : la dernière release GitHub est comparée au tag installé ;
- Proton et Proton Experimental : Quark importe un build Steam local plus récent
  s'il en existe un.

Les mises à jour sont installées en arrière-plan, sans bloquer l'interface. Une
notification indique les builds mis à jour, ou les builds dont la mise à jour a
échoué. La vérification réseau utilise un délai de 15 s par dépôt.

## Vérifications

- `cargo test --locked` : 439 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 21 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 56 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.12 partout.
