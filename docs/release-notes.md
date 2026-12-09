# Quark 2.4.8 — premier lancement Epic silencieux et commandes nettoyées

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Premier lancement Epic

- **Pas de fausse erreur au démarrage.** Pour un jeu Epic sans chemin de
  sauvegarde, Quark ne lance pas la synchro cloud tant que le préfixe Wine n'a
  pas de `user.reg`. Une ligne est écrite dans `session.log`, aucune notice
  rouge n'apparaît.
- **La partie démarre quand même.** Le lancement n'est jamais bloqué. La
  synchronisation complète reste exécutée après la session.

## Commandes Tauri

- **Restes des profils supprimés.** `profile_save`, `profile_delete` et
  `profile_apply` ne figurent plus dans `build.rs` ni dans les capacités.
  `launch_profiles` reste lu pour ne pas casser les anciennes configurations.
- **Commande inutilisée retirée.** `get_game` disparaît du gestionnaire et des
  autorisations. Les boutons de fenêtre restent : `win_close` et
  `win_minimize` sont appelés via `data-win`.
- **Test de cohérence.** Un test d'interface compare les attributs
  `#[tauri::command]`, `build.rs` et `capabilities/default.json`.

## Sauvegardes

- **Documentation fidèle au code.** Le wiki et le guide de vérification ne
  promettent plus une sauvegarde ou une restauration manuelle depuis la fiche :
  Quark sauvegarde avant et après la session avec `ludusavi wrap`, dans le
  dossier central choisi dans les Réglages.

## Vérifications

- `cargo test --locked` : 431 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 20 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 52 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.8 partout.
