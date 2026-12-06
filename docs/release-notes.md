# Quark 2.3.5 — ACL Tauri, clé Nexus et sauvegardes Ludusavi au démarrage

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **Onglet Mods et catalogue Recomp réparés.** `game_mods` et
  `recomp_catalog` sont déclarés dans `build.rs` et autorisés par la
  capability Tauri. Les erreurs « Command not allowed by ACL » disparaissent.
- **Clé API Nexus dans les Réglages.** La clé facultative est maintenant
  visible dans Réglages → Illustrations, à côté de SteamGridDB, RAWG et IGDB,
  avec un lien direct vers la page API de Nexus Mods. Elle reste stockée
  uniquement dans la configuration locale.
- **Sauvegardes Ludusavi au démarrage.** Quark analyse tous les jeux de la
  bibliothèque, sauvegarde ceux dont Ludusavi trouve des fichiers et affiche
  une progression en temps réel avec le nombre de fichiers et de jeux
  sauvegardés. Le dossier de sauvegarde se choisit dans l'assistant de premier
  lancement et dans Réglages → Sauvegardes.
- **Sauvegardes des jeux locaux.** Les jeux ajoutés à la main utilisent le même
  pipeline que les jeux de boutique, avec leur préfixe Wine et leurs dossiers
  personnalisés.
- **Test de non-régression ACL.** La suite UI vérifie que chaque commande
  appelée par l'interface est déclarée dans `build.rs` et autorisée par
  `capabilities/default.json`.

## Corrections et robustesse

- Les champs de clés API ne sont plus envoyés comme `null` quand ils sont
  vidés, ce qui évitait un réglage invalide.
- Le compteur de fichiers sauvegardés vient de la sortie Ludusavi, pas d'une
  estimation de l'interface.
- Une sauvegarde globale déjà en cours n'est pas relancée en double.
- Les jeux inconnus du manifeste Ludusavi sont ignorés sans faire échouer les
  autres.

## Vérifications

- `cargo fmt --all -- --check` passe.
- `cargo clippy --all-targets --locked -- -D warnings` passe.
- `cargo test --workspace --locked` : 407 tests verts, 3 ignorés.
- `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` passe.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 17 tests verts.
- `node --test ui-tests/*.test.mjs` : 20 tests verts.
- `tools/check-version.sh` confirme la version 2.3.5 partout.
