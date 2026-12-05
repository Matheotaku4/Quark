# Quark 2.3.2 — AppImage, ajout simplifié et durcissement

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **AppImage et mise à jour interne.** Quark publie pour la première fois une
  AppImage x86_64 (`quark-2.3.2-linux-x86_64.AppImage`). Lancée depuis ce
  fichier, Quark télécharge la nouvelle AppImage, vérifie sa somme SHA-256 et
  sa signature minisign, remplace le fichier atomiquement puis redémarre.
- **Ajout d'un jeu plus direct.** La modale ne demande plus que le nom,
  l'exécutable et les arguments. Un exemple grisé aide à saisir les options
  (`Ex. : -windowed -novid`). Choisir une fiche Steam continue d'enregistrer
  les métadonnées, sans afficher de champs supplémentaires.
- **Recherche Steam conservée.** La liste apparaît pendant la saisie et
  `Suivant` ouvre toujours l'étape des illustrations.

## Corrections

- Les adresses IPv6 mappées IPv4 (`::ffff:127.0.0.1`,
  `::ffff:169.254.169.254`) sont refusées par le filtre anti-SSRF.
- Le poids des runtimes Proton sature au lieu de déborder sur un nom de
  version inhabituel.
- Les archives itch.io sont plafonnées à 32 Gio décompressés et 100 000
  entrées.
- Le total des succès GOG suit les lignes réellement renvoyées.
- Les compteurs `N jeux` sont traduits même au milieu d'une phrase.
- Les en-têtes JPEG et WebP tronqués sont couverts par des tests.
- La mise à jour intégrée choisit l'AppImage quand Quark tourne depuis une
  AppImage, et l'archive sinon.

## Vérifications

- `cargo fmt --all -- --check` passe.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` passe.
- `cargo test --workspace --locked` : 413 tests verts, 3 ignorés.
- `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` passe.
- `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` passe.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 17 tests verts.
- `node --check` passe sur les fichiers JavaScript.
- `node --test ui-tests/*.test.mjs` : 12 tests verts.
- `tools/check-version.sh` confirme la version 2.3.2 partout.
- `cargo tauri build --bundles appimage` produit une AppImage x86_64.

Les contrôles manuels restants sont décrits dans
[`docs/verification/2.3.2/README.md`](verification/2.3.2/README.md).
