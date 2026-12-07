# Quark 2.4.3 — corrections d'audit

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Corrections

- **Suppression du dossier d'un jeu sécurisée.** Quark refuse les dossiers
  personnels, système et partagés, ainsi que les dossiers qui contiennent encore
  un autre jeu. La modale de suppression permet de choisir un autre dossier, et
  le verrou de la bibliothèque est libéré avant la suppression.
- **Badge « défaut » fiable.** L'interface compare les valeurs réelles du jeu
  aux défauts globaux ; une valeur héritée devenue différente n'est plus
  présentée comme identique.
- **Suppression par lot explicite.** La modale rappelle que les dossiers des
  jeux ne sont pas supprimés.
- **Clés de traduction brutes.** Les libellés des valeurs par défaut et des
  variables d'environnement sont traduits dans les six langues.
- **Lien conservé après réinstallation.** Un jeu Epic ou itch.io réinstallé
  garde son identifiant de fiche Quark, sa couverture et ses dossiers de
  sauvegarde personnalisés.
- **Commandes Tauri inutilisées retirées.** Sept commandes jamais appelées et
  leurs permissions ont été supprimées.
- **Documentation sans versions figées.** Le wiki, le README et le site
  suivent la version courante ; les scripts de version détectent les anciens
  noms d'archive.

## Vérifications

- `cargo fmt --all --check` et `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` : aucune sortie.
- `cargo clippy --all-targets --locked -- -D warnings` : aucune sortie.
- `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` : aucune sortie.
- `cargo test --locked` : 434 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 19 tests verts.
- `node --test ui-tests/*.test.mjs` : 34 tests verts.
- `tools/check-version.sh` confirme la version 2.4.3 partout.
