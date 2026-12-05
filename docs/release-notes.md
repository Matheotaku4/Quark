# Quark 2.3.1 — IGDB et identifiants automatiques

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **IGDB.** Un Client ID et un secret Twitch/IGDB facultatifs débloquent les
  couvertures, bannières, captures, bandes-annonces, genres, développeurs et
  dates de sortie des jeux non Steam. Les identifiants restent locaux.
- **RAWG et IGDB automatiques.** Quark détermine lui-même les identifiants à
  partir du titre, sans tenir compte des suffixes d'édition comme `GOTY` ou
  `Remastered`. Les boutons de recherche manuelle restent disponibles dans les
  réglages du jeu.
- **Illustrations enrichies.** SteamGridDB et le CDN Steam gardent la priorité,
  puis IGDB fournit couverture, bannière et captures, et RAWG sert de dernier
  recours pour la couverture.
- **Anciennes archives supprimées.** Les archives et signatures de mise à jour
  sont nettoyées au démarrage et après une installation réussie. L'ancien
  binaire reste présent jusqu'au prochain lancement réussi.

## Corrections

- La commande IGDB est maintenant autorisée par les permissions Tauri.
- L'ajout d'un jeu affiche la recherche Steam pendant la saisie, préremplit le
  titre et les données, puis propose les illustrations avant `Ajouter`.
- Les jeux récents du tray apparaissent à plat entre `Ouvrir Quark` et
  `Fermer Quark`.
- Le menu contextuel n'est plus recouvert par la barre de défilement.

## Limites connues

- IGDB et RAWG nécessitent des identifiants personnels. Sans eux, les jeux non
  Steam gardent leurs visuels locaux.
- La correspondance automatique peut être trop prudente sur les titres très
  courts ou très différents du titre officiel ; le champ ID et le bouton de
  recherche manuelle permettent de corriger.
- Le nettoyage des archives ne touche qu'aux fichiers produits par le
  téléchargement de mise à jour, jamais aux autres fichiers du dossier.

## Vérifications

- `cargo fmt --all -- --check` passe.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` passe.
- `cargo test --workspace --locked` : 405 tests verts, 3 ignorés.
- `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` passe.
- `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` passe.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 17 tests verts.
- `node --check` passe sur les fichiers JavaScript.
- `node --test ui-tests/*.test.mjs` : 12 tests verts.
- `tools/check-version.sh` confirme la version 2.3.1 partout.

Les contrôles manuels restants sont décrits dans
[`docs/verification/2.3.1/README.md`](verification/2.3.1/README.md) : IGDB avec
de vrais identifiants, RAWG avec une vraie clé, correction d'une correspondance
automatique et nettoyage après une mise à jour réelle.
