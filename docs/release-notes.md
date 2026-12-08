# Quark 2.4.6 — installateur Windows, mods et boutiques

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Installation guidée

- **Ajout par installateur.** La fenêtre d'ajout propose d'installer le jeu avec
  Wine depuis un fichier `.exe` ou `.msi`, sans passer par le terminal.
- **Préfixe et runtime visibles.** Avant de lancer l'installateur, Quark affiche
  le préfixe, le runtime et le type de fichier. Le journal d'installation reste
  accessible ensuite.
- **Exécutable choisi après coup.** Une fois l'installateur terminé, Quark
  propose de sélectionner l'exécutable du jeu et l'ajoute à la bibliothèque.

## Mods

- **Pagination et recherche.** L'onglet Mods filtre par source, recherche dans
  la source active et pagine les résultats par vingt.
- **Nexus Mods configurable.** Une fenêtre dédiée enregistre la clé API Nexus
  depuis les réglages ou depuis l'onglet Mods.
- **Catalogue élargi.** Les nouveautés, tendances et mises à jour Nexus sont
  fusionnées et dédoublonnées pour rendre la recherche utile.

## Boutiques

- **Résumé avant téléchargement.** Quark affiche le jeu, le dossier de
  destination et la taille annoncée avant de lancer une installation Epic ou
  GOG.
- **Progression sur la fiche.** Le pourcentage, la vitesse et le temps restant
  apparaissent directement sur la carte du jeu pendant le téléchargement.
- **Ajout automatique.** Une installation réussie est immédiatement reliée à la
  bibliothèque Quark, sans étape d'adoption manuelle.
- **Pas de `WINEDLLOVERRIDES` hérité.** Les jeux ajoutés automatiquement ne
  reprennent pas cette variable des réglages par défaut.

## Sauvegardes et métadonnées

- **Configuration Ludusavi corrigée.** `winePrefix` est écrit comme une liste,
  `installDir` et le champ inconnu `executables` sont retirés. Ludusavi ne sort
  plus avec le code 2 au lancement.
- **Métadonnées RAWG actualisées.** Une actualisation remplace désormais les
  anciens développeur, genres, date et description au lieu de les conserver.
- **Erreurs RAWG remontées.** Un échec de résolution ou de lecture RAWG affiche
  le message réel au lieu d'un texte générique.

## Interface

- **Logo redimensionnable.** Des poignées autour du logo permettent de régler
  sa taille directement dans la fiche du jeu.
- **Icônes carrées.** Les jaquettes d'icônes remplissent leur carré sans bandes
  et gardent un fond transparent.
- **Visionneuse d'images.** Les captures et illustrations utilisent toute la
  place disponible.

## Vérifications

- `cargo test --locked` : 428 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 19 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 51 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.6 partout.
