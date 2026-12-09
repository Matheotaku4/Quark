# Quark 2.4.9 — première synchro cloud Epic

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Première synchro cloud Epic

- **Le préfixe est prêt avant le téléchargement.** Au premier lancement d'un
  jeu Epic sans overlay EOS, Quark initialise le préfixe Wine avant la synchro
  descendante. La sauvegarde du cloud est téléchargée avant que le jeu puisse
  en créer une plus récente.
- **Un échec ne bloque pas la partie.** Si le préfixe ne peut pas être
  initialisé, la raison est écrite dans `session.log`, sans notice rouge. Le
  jeu démarre quand même et la synchro complète après session reste inchangée.
- **Les autres cas sont intacts.** GOG, un jeu Epic avec un dossier de
  sauvegarde choisi, un préfixe déjà initialisé et une synchro cloud désactivée
  ne passent pas par cette initialisation.

## Tests

- Les conditions d'initialisation sont couvertes sans réseau : Epic sans
  sauvegarde ni `user.reg`, préfixe déjà initialisé, préfixe Proton avec
  `pfx/user.reg`, jeu GOG, sauvegarde personnalisée et synchro désactivée.

## Vérifications

- `cargo test --locked` : 431 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 21 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 52 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.9 partout.
