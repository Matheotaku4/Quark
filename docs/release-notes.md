# Quark 2.3.4 — Catalogue RecompLauncher, onglet Mods et onglets configurables

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **Catalogue RecompLauncher dans la Boutique.** Un onglet Recomp liste les
  portages natifs de jeux console publiés sur recomplauncher.com : recherche,
  filtre Linux, nombre de téléchargements et cache local. Le catalogue complet
  n'est téléchargé qu'à la première ouverture ou après expiration du cache.
- **Onglet Mods sur la fiche d'un jeu.** Les mods sont regroupés depuis
  Thunderstore, GameBanana et Nexus Mods. Thunderstore et GameBanana
  fonctionnent sans compte ; Nexus Mods utilise une clé API personnelle
  facultative, stockée uniquement dans la configuration locale. Une source en
  panne n'empêche pas les autres de s'afficher.
- **Onglets configurables.** Chaque jeu choisit les onglets visibles dans sa
  fiche, et les réglages généraux définissent les onglets proposés aux nouveaux
  jeux ainsi que l'onglet ouvert par défaut. Les configurations existantes
  conservent tous les onglets.
- **Sources de mods par jeu.** Thunderstore, GameBanana et Nexus peuvent être
  renseignés dans les réglages du jeu. Laissés vides, ils sont détectés à partir
  du nom du jeu pour les titres les plus courants.

## Corrections et robustesse

- Les requêtes de mods et de catalogue tournent hors du fil de l'interface.
- Les liens de mods et de portages s'ouvrent dans le navigateur, jamais dans
  Quark.
- Les réponses distantes sont validées avant affichage et les erreurs d'une
  source restent visibles sans masquer les résultats des autres.

## Vérifications

- `cargo fmt --all -- --check` passe.
- `cargo clippy --all-targets --locked -- -D warnings` passe.
- `cargo test --locked` : 405 tests verts, 3 ignorés.
- `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` passe.
- `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` passe.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 17 tests verts.
- `node --check` passe sur les fichiers JavaScript.
- `node --test ui-tests/*.test.mjs` : 18 tests verts.
- `tools/check-version.sh` confirme la version 2.3.4 partout.
