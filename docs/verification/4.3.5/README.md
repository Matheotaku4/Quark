# Vérification de Quark 4.3.5

Date : 2026-12-31. Périmètre : revue complète du projet (cœur, natif, interface,
backend, documentation et distribution), corrections de bugs et
d'incohérences, optimisations par image, puis publication de la version 4.3.5.

Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0, VM
partagée à 4 cœurs. Ni `flatpak`, ni `desktop-file-validate`, ni
`appstreamcli`, ni `flatpak-builder-lint`, ni `makepkg`, ni serveur X ou
Wayland dans le conteneur.

Statut : cette fiche décrit l'état avant la publication ; la version à jour
est celle de `main` après le tag et la mise à jour des sommes AUR.

## Changements couverts

### Cœur (`src/`)

- **Réseau et validation** (`src/net.rs`, `src/config/types.rs`) : `is_public_v6`
  refuse les IPv4 mappées ou compatibles, NAT64 `64:ff9b::/96` et
  `64:ff9b:1::/48`, `100::/64`, 6to4 `2002::/16`, Teredo `2001::/32` et
  site-local `fec0::/10` ; test
  `les_adresses_ipv6_derivees_ou_reservees_sont_refusees`. Toutes les lectures
  HTTP passent par `crate::net::json/text/bytes` avec une taille maximale.
  `valid_env_name` refuse les blancs, `=` et NUL.
- **Steam et succès** (`src/steamlib.rs`, `src/achievements_file.rs`) :
  `manifest_installed` exige le bit « installé », le jeu dans le manifeste, un
  `installdir` sûr et le dossier présent ; test
  `un_manifeste_perime_ou_sans_dossier_n_est_pas_installe`. Les définitions de
  succès sont plafonnées à 4 Mio.
- **itch.io, recommandations, outils** (`src/providers/itch.rs`,
  `src/reco.rs`, `src/providers/tools.rs`) : pagination des clés détenues sur
  la taille brute de la page avant dédoublonnage, arrêt si page ou clés vides ;
  dédoublonnage des jeux proches sans tenir compte de la casse, fin de session
  sans débordement (deux nouveaux tests) ; fichiers temporaires nommés avec
  `config::new_id()`.

### Natif (`quark/src/`)

- **Wayland et fenêtre masquée** (`wayland.rs`, `window.rs`, `main.rs`) : les
  offres de sélection et de dépôt en attente sont détruites proprement, sans
  mélange des types MIME ; `pump_hidden` pompe les événements cachés (Wayland
  drain/flush, X11 sélection et raccourci global) et `window_fd` est toujours
  surveillé.
- **Rendu et texte** (`gfx.rs`, `ui.rs`, `text.rs`, `images.rs`, `media.rs`,
  `shots.rs`, `tray.rs`) : origine du dégradé AVX2 corrigée (`x0`), test
  `le_degrade_avx2_commence_a_son_origine` ; alpha des glyphes avec clip
  arrondi ; rayon conservé par `begin_scroll`/`end_scroll` ; états du bouton
  d'icône « fantôme » ; `line_ranges` tient compte du crénage ; téléchargement
  d'images en flux borné ; `DlHandles` ferme les bibliothèques GStreamer par
  `Drop` ; son de capture dans un fil séparé ; verrou empoisonné de la tirette
  récupéré.

### Application, interface et backend

- **Réglages et stockage** (`app.rs`, `app_settings.rs`, `views/settings.rs`,
  `views/storage.rs`) : détection des runtimes Proton une seule fois via
  `ensure_runtimes` (bouton « Détecter à nouveau » conservé) ; comparaison du
  CSS personnalisé sans clone ; titres et unités traduits
  (`settings.notificationsCard`, `storage.thresholdValue`, `storage.ageDays`) ;
  carte des doublons sans clone des groupes.
- **Fiche, mods et fenêtres** (`views/detail.rs`, `views/mods.rs`,
  `views/modals.rs`, `views/theme_editor.rs`, `views/downloads.rs`,
  `views/mygames.rs`, `views/mod.rs`, `views/bigpicture.rs`, `app_deck.rs`) :
  sélecteur de fichiers avec défilement (molette, barre, sélection visible)
  sans clone ; palette et modale Ajouter sans clones inutiles ; journal sans
  clone avec avis de troncature ; `DETAIL_SCROLL_IDS` complet ; visionneuse de
  captures sans requête réseau en démo ; défilement des mods remis à zéro à la
  recherche et au changement de page, page bornée et enregistrée ; `format_bytes`
  et prix alignés sur la langue ; mode compact de l'éditeur de thèmes à
  1024×680 ; hauteur de la ligne de transfert ; état « Échec » traduit ;
  `bp_pick` trie une seule fois par image.
- **Backend** (`backend.rs`, `app_providers.rs`, `app_tools.rs`,
  `extra_metadata.rs`, `app.rs`, `bench.rs`) : client HTTP partagé
  (`OnceLock`), recherche Steam avec langue et pays de l'interface, nettoyage
  de la progression et de la couche Epic, suppression d'un jeu de boutique sur
  les quatre tables avec sauvegarde, réinitialisation de `save_sync_ts`,
  vérification conservée après vidage du cache, fusion des identifiants sans
  écrasement, message `microfill`.

### Documentation et distribution

- Compteurs de tests, socket `~/.config/quark/quark.sock`, import/export des
  thèmes, feuille de route, captures du README, recette Flatpak épinglée sur le
  commit de contenu, onglet Mods, « Game defaults », modules de l'architecture,
  dépendances optionnelles et workflow `fuzz.yml` alignés.
- `tools/bump-version.sh` préserve le résumé `bn` du site et met à jour
  `Quark <version>` et l'exemple d'envoi initial AUR ; `tools/check-version.sh`
  contrôle la première section du CHANGELOG, `**Version <version>**`,
  `Quark <version>` et le titre des notes de version.
- Traductions : `whatsnew.body` 4.3.5 dans les six langues et trois nouvelles
  clés ; 1 423 clés identiques, non vides, triées, JSON valide.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark/Cargo.toml --all --check` | verts |
| `cargo clippy --locked --all-targets -- -D warnings` (cœur) | vert |
| `cargo clippy --manifest-path quark/Cargo.toml --locked --all-targets -- -D warnings` | vert |
| `cargo test --locked` (cœur) | 823 passés, 5 ignorés, plus 2 `critical_flows` et 6 `gog_cloud_e2e` |
| `cargo test --manifest-path quark/Cargo.toml --locked` (natif) | 277 passés, 1 ignoré (HLS réseau réel) |
| `./tools/check-version.sh` | `Version alignée : 4.3.5` (sommes AUR `SKIP` avant publication) |
| Clés des six langues | 1 423 clés identiques, non vides, triées en ordre ASCII, JSON valide |
| `git diff --check` | vert |

## Audit

L'audit indépendant unique `freebuff-auditor` est déroulé après la publication ;
ses points utiles et les corrections correspondantes sont reportés dans la
version de cette fiche sur `main`.

## Publication

À compléter après le tag, le workflow `release` et la mise à jour des sommes
AUR.

## Limites et risques restants

- Aucun serveur graphique dans ce conteneur : le sélecteur de fichiers, la
  fiche et la fenêtre masquée n'ont pas été manipulés en direct ; les tests
  unitaires, les rendus hors écran et les workflows CI couvrent les
  changements.
- Les valideurs Flatpak externes, `flatpak` et `makepkg` sont absents ; les
  workflows CI `flatpak`, `rust`, `perf`, `visual` et `release` couvrent ces
  contrôles.
- AUR et Flathub ne sont pas publiés par ce dépôt : paquet `quark-bin` préparé
  (sommes, `.SRCINFO`, README) et recette Flathub épinglée et vérifiée par
  `tools/check-flatpak.sh`, sans envoi amont.
