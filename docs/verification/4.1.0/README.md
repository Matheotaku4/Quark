# Vérification de Quark 4.1.0

Date : 2026-12-30. Périmètre : collections intelligentes, coach backlog,
pré-édition IME Wayland, presse-papiers X11 INCR, test de fumée Wayland en CI,
corrections de documentation, mise à jour des actions et publication de la
4.1.0. Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0 ;
ni weston, ni Xvfb, ni `wl-clipboard`, ni flatpak, ni minisign n'étaient
installés dans ce conteneur (minisign 0.12 officiel téléchargé pour vérifier
les signatures).

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté après les commits
de fonctionnalités et de préparation. Constats utiles corrigés dans
`1165146` : formatage de la crate native (le job `build` de la CI était rouge),
clé `collections.addRule` absente des six langues, arrondi des curseurs qui
modifiait le modèle « Oubliés » (180 → 175 jours) dès son ouverture, bouton
« Un autre » du coach qui pouvait réafficher le même jeu (tirage écarté mis en
cache), pré-édition IME non effacée au changement de champ, morceau INCR
orphelin au plafond de 4 Mio (les morceaux suivants sont désormais lus et
jetés jusqu'à la propriété vide de fin), puces de collections ajoutées aussi à
la grille, et clés des six catalogues remises dans l'ordre. Tests ajoutés :
modèle ouvert sans modification de ses règles, « Un autre » écarte le jeu
courant, pré-édition effacée au changement de champ.

## Changements couverts

- **Collections et coach** (`2949cac`, `1165146`) : `src/collections.rs`
  (dix types de règles, modes ET/OU, quatre modèles, `DaySecs`),
  `src/coach.rs` (temps, humeur, fraîcheur, raisons, tirage déterministe
  avec exclusion, statistiques), persistance `config.json`, export/import des
  profils portables, UI (barre latérale et grille, modale d'édition, carte
  Accueil) et six langues (1646 clés identiques, `collections.addRule`
  comprise).
- **Interface et plateforme** (`5fcd4be`, `1165146`) : pré-édition IME
  wayland affichée soulignée au curseur et effacée au changement de champ ;
  INCR X11 bidirectionnel (morceaux de 32 Kio, plafond de collage 4 Mio).
- **CI Wayland** (`5711fb7`) : `tools/wayland-smoke.sh` lance weston avec le
  backend X11 sous Xvfb (siège X11) et `wl-clipboard` ; dépendance `xvfb`
  ajoutée au workflow `rust.yml`. Le job `wayland` du run `52768254869` est
  vert, ce qui valide le backend Wayland, les images présentées et l'offre de
  presse-papiers sous un vrai compositeur Weston.
- **Documentation** (`0c9162c`, `1165146`) : README, README de `quark`, wiki
  (accueil et bibliothèque), feuille de route, audit `unsafe`, CHANGELOG et
  notes de version 4.1.0 ; métadonnées Flatpak (date et description 4.1.0),
  site, `whatsnew.body` dans les six langues.
- **Version et publication** : `tools/bump-version.sh 4.1.0`, commit de
  version `0c9162c`, épinglage Flatpak sur `1165146` puis commit `f73e1a4`.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark/Cargo.toml --check` | verts |
| `cargo clippy --all-targets --all-features --locked -- -D warnings` | vert (cœur) |
| `cargo clippy --manifest-path quark/Cargo.toml --all-targets --locked -- -D warnings` | vert (application native) |
| `cargo test --locked` (cœur) | 770 tests verts, 5 ignorés |
| `cargo test --manifest-path quark/Cargo.toml --locked` | 234 tests natifs verts, 1 ignoré (HLS réseau réel) |
| `./tools/ci-rust-checks.sh` | vert (code de sortie 0) |
| `./tools/check-version.sh` | `Version alignée : 4.1.0` |
| `./tools/check-flatpak.sh` | vert (valideurs externes absents, signalés) |

## Publication

- Commit de version `0c9162c`, épinglage Flatpak `f73e1a4`, tag `v4.1.0`
  créé sur `f73e1a4` après la CI verte.
- Workflow `release` (run `52769426460`) vert ; release publiée :
  https://github.com/Matheotaku4/Quark/releases/tag/v4.1.0 (non brouillon,
  pas une pré-release, 12 assets).
- `sha256sum -c` : 4/4 OK (archive, `.deb`, AppImage, Flatpak).
- Signatures minisign vérifiées avec `assets/minisign.pub` (minisign 0.12) :
  les 4 signatures et leurs commentaires sont valides.
- `quark --version` : `Quark 4.1.0` pour l'archive extraite, le `.deb`
  extrait et l'AppImage (`--appimage-extract`) localement ; pour le Flatpak,
  l'étape `Flatpak` du workflow release a exécuté
  `flatpak run io.github.matheotaku4.quark --version` avec succès.
- Sommes AUR `quark-bin` mises à jour depuis les assets publiés (`ae022d7`) :
  archive
  `7febf9a17733b6a8d2338d85ee2fe78a30349dcd9267284a376f5e26778b858b`,
  `LICENSE`
  `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b`.
- CI `main` sur `f73e1a4` : Rust (run `52768254869`, jobs `build`, `wayland`
  et `msrv`), flatpak (run `52768255018`), perf et visual verts.

## Limites et risques restants

- **Limites d'interface encore ouvertes** : AT-SPI non implémenté, raccourci
  global Wayland limité au focus (pas de portail GlobalShortcuts), XIM X11
  absent, scaling fractionnaire Wayland logiciel (upscale), presse-papiers
  Wayland écrit en un seul bloc bloquant. Elles sont documentées dans README,
  CHANGELOG et la feuille de route.
- **Coach backlog** : les règles fondées sur HowLongToBeat, ProtonDB ou les
  succès, les objectifs doux, les statistiques valeur/coût/date estimée et la
  roulette pondérée restent hors 4.1.0 ; le budget de temps compare la durée
  moyenne des dernières sessions et ne pénalise aucun jeu sans historique.
- **AUR et Flathub** : recettes prêtes (sommes AUR à jour, manifeste Flatpak
  épinglé et testé par le workflow `flatpak`) mais publication externe non
  effectuée, compte mainteneur requis.
- **Jeu réel, GPU, Deck, compositeurs de bureau autres que Weston** : hors
  périmètre du conteneur.
