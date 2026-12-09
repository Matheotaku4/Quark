# Quark 2.4.11 — bouton du gestionnaire Proton réparé

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Correctif

- **Le verre de vin rouvre le gestionnaire.** L'action `proton` manquait dans le
  routeur d'actions de `app.js`. Le bouton était rendu, mais le clic ne trouvait
  aucune action et ne faisait rien. L'action est maintenant reliée à
  `protonManagerModal`.
- **Non-régression couverte.** Un test vérifie que l'action `proton` existe et
  appelle `protonManagerModal`, et un autre vérifie que la modale se rend avec
  la liste des canaux.

## Rappel 2.4.10

- Gestionnaire Proton pour Proton, Proton Experimental, CachyOS latest et
  GE-Proton latest. Seuls les builds installés ici sont proposés aux jeux.
- `SteamAppId` et `SteamGameId` numériques pour éviter le plantage de
  ProtonFixes sur un préfixe Quark.

## Vérifications

- `cargo test --locked` : 437 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 21 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 56 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.11 partout.
