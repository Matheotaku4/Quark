# Vérification de Quark 4.2.0

Date : 2026-12-30. Périmètre : Crash Doctor, gestion du stockage, retrait des
collections dynamiques et du coach backlog, publication de la 4.2.0.
Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0 ; ni
`flatpak`, ni `desktop-file-validate`, ni `appstreamcli`, ni
`flatpak-builder-lint` n'étaient installés dans ce conteneur (minisign 0.12
officiel téléchargé pour vérifier les signatures).

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté après les commits
de fonctionnalités et de préparation. Constats utiles corrigés dans `97172db`
et `f14ebf3` : sessions Steam comptées comme plantages (code de sortie inconnu
sans signal désormais non anormal, capture ignorée pour les jeux lancés par
Steam) ; journal Wine réaliste (`err:module:attach_process_dlls`) classé
préfixe corrompu au lieu de DLL manquante (`d3dx9_43.dll` → recette
`missing_dll` et Winetricks `d3dx9`) ; dossiers protégés et partagés pour les
actions stockage (liste commune avec la suppression des boutiques, autres
installations d'un jeu comprises) ; recréation de préfixe limitée aux dossiers
qui ressemblent à un préfixe Wine et qui ne contiennent pas le jeu, chemin
affiché dans la confirmation ; sauvegarde de registre manquante refusée à
l'annulation ; relecture de l'historique des plantages à chaque image corrigée ;
fuite des données réelles en mode démonstration (historique des plantages et
scan disque) ; actions stockage et annulation refusées pendant une partie.
Tests ajoutés : 4 côté cœur (780 tests unitaires), 1 côté natif (233 tests).
Points d'audit non traités : déplacement du bloc d'interface du stockage hors
de `views/settings.rs`, fusion des cartes Disque redondantes.

## Changements couverts

- **Retrait des collections et du coach** (`04a5ad3`) : `src/coach.rs`,
  `src/collections.rs`, interface (accueil, bibliothèque, éditeur), export de
  profil et traductions retirés ; le champ `collections` d'une configuration
  4.1 reste toléré à la lecture et ignoré.
- **Crash Doctor** (`5e1163d`, `d842358`, `97172db`, `f14ebf3`) :
  `src/crash.rs`, base de recettes versionnée `src/crash_recipes.json` (13
  recettes et un cas inconnu), capture automatique du journal et du code de
  sortie sur fin anormale ou session de moins de 60 s, analyse locale hors
  ligne avec confiance et extrait, correctifs confirmés et annulables
  (Winetricks, override DLL, runtime Proton, variable d'environnement,
  réparation du registre, recréation du préfixe avec sauvegarde), historique
  par jeu avec résultat, onglet Réglages → Crash et modale.
- **Gestion du stockage** (`5e1163d`, `d842358`, `97172db`, `f14ebf3`) :
  `src/storage.rs`, vue par disque et par catégorie, détail par jeu, déplacement
  avec copie vérifiée puis chemins mis à jour, archivage `.tar.gz` vérifié avec
  index et restauration, désinstallation gardant préfixe et sauvegardes,
  compression Btrfs zstd avec gain estimé puis mesuré, suggestions, seuil
  d'alerte libre configurable (10 Go par défaut) et alerte avant
  téléchargement.
- **Version et documentation** (`7d1aabc`) : version 4.2.0 partout, notes de
  version, CHANGELOG, README, wiki, feuille de route et métadonnées Flatpak ;
  six langues à 1723 clés identiques, triées. Recette Flatpak épinglée une
  première fois dans `7fec546`.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `./tools/ci-rust-checks.sh` | vert : fmt, Clippy `-D warnings`, 780 tests cœur (+ 2 `critical_flows`, 6 `gog_cloud_e2e`), 233 tests natifs passés, 1 ignoré (HLS réseau réel) |
| `./tools/check-version.sh` | `Version alignée : 4.2.0` |
| `./tools/check-flatpak.sh` | vert (valideurs externes absents, signalés) |
| Clés des six langues | 1723 clés identiques, `"Volume"` en tête puis tri ASCII, JSON valide |
| CI `main` sur `f14ebf3` | Rust, flatpak, perf et visual verts |

## Publication

- Commit de version `7d1aabc`, corrections d'audit `97172db` et `f14ebf3` ;
  tag `v4.2.0` créé sur `f14ebf3` après la CI `main` verte, puis poussé.
- Workflow `release` (run `52797804832`) vert (jobs `test` et `build`) ;
  release publiée : https://github.com/Matheotaku4/Quark/releases/tag/v4.2.0
  (non brouillon, pas une pré-release, 12 assets, publiée le
  2026-12-30T17:15:15Z). Le corps de la release correspond à
  `docs/release-notes.md`.
- `sha256sum -c` : 4/4 OK (archive, `.deb`, AppImage, Flatpak).
- Signatures minisign vérifiées avec `assets/minisign.pub` (minisign 0.12) :
  les 4 signatures et leurs commentaires de confiance sont valides.
- `quark --version` : `Quark 4.2.0` pour l'archive extraite, le `.deb` extrait
  et l'AppImage extraite. Pour le Flatpak, l'étape `Flatpak` du workflow
  release a exécuté `flatpak run io.github.matheotaku4.quark --version` avec
  succès ; `flatpak` est absent de ce conteneur.
- Sommes AUR `quark-bin` mises à jour depuis les assets publiés (`8a7ced4`) :
  archive
  `ce9dcf1e41ccfca68b49f4afb9ae7b0ea0e8050908de309c8c2e8c6dcde3a8ea`,
  `LICENSE`
  `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b`
  (inchangée).
- Recette Flatpak épinglée sur `f14ebf3f7b1a6bc7b85e6b9ddf670afac3c9deb1`
  (`50c4da8`) : commit de la 4.2.0 qui contient les correctifs d'audit ;
  `cargo-sources.json` inchangé (dépendances inchangées) et
  `tools/check-flatpak.sh` vert.
- Les commits `8a7ced4` (sommes AUR) et `50c4da8` (épinglage Flatpak) sont
  postérieurs au tag `v4.2.0` : le tag porte encore les sommes AUR 4.1.0 et
  l'épinglage Flatpak `7d1aabc`. Les binaires publiés sont bien construits
  depuis `f14ebf3` ; les recettes à jour sont sur `main` (tag non déplacé,
  les assets publiés étant liés à `f14ebf3`).

## Limites et risques restants

- Les nouveaux écrans Crash Doctor et Disque n'ont pas été inspectés
  visuellement dans ce conteneur ; un vrai crash de jeu et une vraie
  compression Btrfs n'ont pas été exercés.
- Flatpak absent du conteneur : le bundle a été installé et lancé uniquement
  dans le workflow release.
- AUR et Flathub : recettes prêtes (sommes AUR à jour, manifeste Flatpak
  épinglé et testé par le workflow `flatpak`) mais publication externe non
  effectuée, compte mainteneur requis.
- Limites d'interface déjà ouvertes : AT-SPI non implémenté, raccourci global
  Wayland limité au focus, XIM X11 absent, scaling fractionnaire Wayland
  logiciel, presse-papiers Wayland écrit en un seul bloc bloquant.
- Crash Doctor : recettes locales statiques, partage communautaire non
  implémenté ; les jeux gérés par Steam ne sont ni déplacés ni archivés.
