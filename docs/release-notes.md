# Quark 2.3.3 — Jeux aléatoires sur l'accueil et retrait de l'intégration Steam

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **« À découvrir dans Mes jeux » sur l'accueil.** Un espace tire jusqu'à huit
  jeux aléatoires parmi les titres Epic Games, GOG et itch.io de « Mes jeux ».
  Le bouton de mélange renouvelle la sélection. L'espace apparaît aussi quand la
  bibliothèque locale est vide.
- **Intégration Steam retirée.** Quark ne lit plus les bibliothèques Steam,
  n'importe plus les jeux installés et ne demande plus de clé Web API ni de
  SteamID64. La boutique Steam, la recherche de métadonnées Steam et les jeux
  déjà ajoutés localement restent disponibles.
- **Quitter ne laisse plus le jeu orphelin.** À la fermeture de Quark, le groupe
  de processus du jeu est fermé proprement, avec un court délai avant le
  `SIGKILL`.
- **Manette plus sûre.** Les événements sont ignorés pendant une partie et les
  actions du mode Deck ne peuvent plus arrêter un jeu par accident.
- **Réglages plus prudents.** Les clés API et secrets clients sont masqués dans
  le formulaire, et les commandes Steam obsolètes ont été retirées de l'IPC et
  des capacités Tauri.

## Corrections et nettoyage

- Les champs de configuration morts (`sidebar_row_height`, `banner_scale`,
  `overview_width`) sont supprimés.
- Les tests UI couvrent le nouvel espace de l'accueil et l'absence de Steam dans
  « Boutiques & outils ».
- La documentation et la vitrine ne promettent plus l'import de bibliothèque
  Steam ni les succès Steam.

## Vérifications

- `cargo fmt --all -- --check` passe.
- `cargo clippy --all-targets --locked -- -D warnings` passe.
- `cargo test --locked` : 396 tests verts, 3 ignorés.
- `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` passe.
- `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` passe.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 17 tests verts.
- `node --check` passe sur les fichiers JavaScript.
- `node --test ui-tests/*.test.mjs` : 14 tests verts.
- `tools/check-version.sh` confirme la version 2.3.3 partout.
