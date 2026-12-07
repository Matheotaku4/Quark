# Quark 2.4.2 — peaufinage avant 2.5

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **Identifiants complétés automatiquement.** À l'ajout d'un jeu, puis au
  démarrage pour les jeux incomplets, Quark résout les identifiants
  SteamGridDB, RAWG et IGDB encore absents. Chaque source reste indépendante :
  une clé manquante n'empêche pas les autres.
- **Barre HowLongToBeat proportionnelle.** La fiche affiche une barre de 0 à la
  durée completionniste, segmentée en principal, extras et complétion, avec un
  repère pour le temps de jeu réel.
- **Visionneuse d'images intégrée.** Un clic sur une capture l'ouvre dans une
  lightbox interne au lieu du navigateur.
- **Navigation à la souris.** Les boutons précédent et suivant de la souris
  parcourent l'historique des jeux et des vues.
- **Mise à jour détaillée.** La fenêtre de mise à jour montre la version
  actuelle, la dernière version publiée et le résumé des changements GitHub.

## Interface

- **En-tête de jeu allégé.** Les tags ne sont plus empilés sous le logo ; ils
  restent disponibles dans l'onglet Aperçu.
- **Liste redimensionnable.** La largeur de la liste se règle en faisant
  glisser sa bordure, sans passer par les Réglages.
- **Largeur des vignettes.** Le curseur est déplacé en haut de la grille, avec
  un aperçu immédiat.
- **Recherche d'illustrations.** Choisir une image ne referme plus la liste des
  résultats.
- **Cache d'illustrations.** L'URL locale porte la date de modification du
  fichier : une nouvelle image s'affiche sans redémarrer.
- **Onglet Général.** L'ancien onglet Apparence est renommé et regroupe les
  réglages généraux.

## Mémoire et arrière-plan

- **Fermeture vers la notification.** La WebView est détruite et la mémoire
  libre est rendue au système par `malloc_trim`.
- **Caches vidés en arrière-plan.** Les caches de la fiche et le lecteur HLS
  sont libérés quand la fenêtre n'est plus visible.

## Vérifications

- `cargo test --locked` : 432 tests verts, 5 ignorés.
- `cargo clippy --all-targets --locked -- -D warnings` : aucune sortie.
- `cargo fmt --all --check` : aucune sortie.
- `node --test ui-tests/*.test.mjs` : 29 tests verts.
- `tools/check-version.sh` confirme la version 2.4.2 partout.
- Le crate `quark-tauri` est compilé et testé par le CI de release (GTK/WebKit
  ne sont pas installés dans l'environnement de rédaction).
