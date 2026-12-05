# Quark 2.3.0 — profils, installateurs et entretien

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **Sauvegardes GOG détectées.** Quark lit les préfixes GOG pour proposer les
  dossiers de sauvegarde, mémorise le choix et accepte un chemin manuel. La
  détection demande un préfixe déjà initialisé.
- **Médias et métadonnées RAWG.** Les jeux non Steam peuvent récupérer visuels,
  genres, descriptions et dates de sortie. La clé API est facultative, reste
  locale, et les résultats affichent l'attribution RAWG.
- **Installateurs `.exe` et `.msi`.** Ils s'exécutent dans le préfixe du jeu,
  avec journal, annulation et choix de l'exécutable créé. Un `.msi` nécessite
  `msiexec.exe` dans le préfixe.
- **Profils de lancement réutilisables.** Arguments, variables d'environnement,
  Proton et options sont enregistrés une fois puis appliqués à un ou plusieurs
  jeux. Le préfixe et l'exécutable ne sont jamais modifiés.
- **Entretien des préfixes et caches.** Les réglages listent les préfixes
  orphelins, les jeux à vérifier et les caches de shaders. La suppression est
  confinée aux dossiers gérés par Quark, et un contrôle par jeu détaille
  l'exécutable, l'installation, le préfixe et le cache.
- **Jeux récents dans le tray.** Le menu de clic droit propose jusqu'à cinq jeux
  récents. Le clic gauche continue seulement d'afficher ou masquer Quark.

## Limites connues

- La détection GOG ne fonctionne pas sur un préfixe absent ou non initialisé ;
  le chemin manuel reste disponible.
- RAWG nécessite une clé API personnelle. Sans clé, les jeux non Steam gardent
  leurs visuels locaux.
- Les installateurs `.msi` supposent `msiexec.exe` présent dans le préfixe.
- Les jeux récents du tray ne sont proposés que si leur exécutable existe et
  qu'au moins une édition est installée.

## Vérifications

- `cargo fmt --all -- --check` passe.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` passe.
- `cargo test --workspace --locked` : 395 tests verts, 3 ignorés.
- `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` passe.
- `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` passe.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 17 tests verts.
- `node --check` passe sur les fichiers JavaScript.
- `node --test ui-tests/*.test.mjs` : 12 tests verts.
- `tools/check-version.sh` confirme la version 2.3.0 partout.

Les contrôles manuels restants sont décrits dans
[`docs/verification/2.3.0/README.md`](verification/2.3.0/README.md) : clic
gauche et droit du tray, installateur graphique, RAWG avec une vraie clé et GOG
avec un vrai préfixe.
