# Vérification de Quark 4.3.0

Date : 2026-12-30. Périmètre : galerie et éditeur visuel de thèmes, carte
Stockage unique et déplacement de l'onglet Disque vers `views/storage.rs`,
correction de la désinstallation Epic Games / GOG, captures, documentation et
publication de la version 4.3.0.

Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0 ; ni
`flatpak`, ni `desktop-file-validate`, ni `appstreamcli`, ni
`flatpak-builder-lint` n'étaient installés dans ce conteneur. Aucun serveur X
ou Wayland n'est disponible : les contrôles visuels passent par `--render`
hors écran.

Cette version est **publiée** : le tag `v4.3.0` pointe sur `440bc73` et la
release GitHub `v4.3.0` contient 12 fichiers (4 archives et 8 fichiers de
somme/signature). La recette Flatpak est épinglée sur `4b00092` (commit des
correctifs d'audit) ; les sommes AUR ont été mises à jour après la publication
(`0b4cb12`).

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté après les commits
de code, de documentation, de captures et d'épinglage Flatpak. Scores : SPEC
8/10, DESIGN 6/10, CORRECTNESS 6/10, QUALITY 6/10 ; le correctif de
désinstallation et la migration ont été jugés solides. Points corrigés dans
`4b00092` :

- **Précision documentaire** : Crash Doctor n'est plus présenté comme une
  nouveauté 4.3 (la page Réglages → Crash date de la 4.2 ; seuls la largeur des
  boutons et la capture sont nouveaux) dans README, `quark/README.md`,
  `CHANGELOG.md`, `docs/release-notes.md`, `wiki/Home.md` et les métadonnées
  Flatpak ; la réparation au chargement est qualifiée partout (« lorsque la
  fiche de boutique est encore installée ») ; la phrase sur les captures est
  corrigée (`all captures were regenerated in the same run`).
- **Recherche des réglages** : mot-clé `atualiser` remplacé par `actualiser`
  dans `card_def` et assertion ajoutée au test
  `l_onglet_disque_regroupe_stockage_et_entretien`.
- **Clés mortes** : `settings.diskTitle` et `settings.maintenanceHint`
  supprimées des six catalogues (1767 clés par langue).

Un audit ciblé de la publication a ensuite vérifié le tag, le workflow, les
assets, les sommes et les recettes AUR : tout est exact, avec une réserve
documentaire levée par la note ci-dessous.

Points relevés et laissés tels quels, assumés : critères de nettoyage de
l'édition locale factice séparés entre l'interface (dossier supprimé) et le
cœur (même exécutable) car ils répondent à deux moments différents ; hauteurs
et dessin des deux sections de la carte Stockage dans des fonctions jumelles
(déjà répétées avant la fusion, rendu vérifié) ; fonctions de démonstration
`seed_demo_storage` et `seed_demo_crash` laissées dans `quark/src/main.rs`
plutôt que déplacées dans `fixtures.rs` ; largeurs de boutons de Crash Doctor
encore calculées à deux endroits ; pas de test de fumée supplémentaire sur le
layout de l'onglet Disque (recherche et rendu hors écran couverts).

## Changements couverts

- **Correction de la désinstallation Epic Games / GOG** (`0dcedd7`, `33dd963`) :
  à l'adoption d'un jeu de boutique, la fiche est créée sans exécutable puis
  seule l'édition de la boutique est ajoutée (`GameDefaults::new_game` dans
  `quark/src/extra_providers.rs`, `App::adopt_provider_game` dans
  `quark/src/app.rs`). Il n'y a plus d'édition locale automatique
  `local:<jeu>` en double. À la désinstallation, `unlink_provider_installation`
  retire cette édition locale factice si son dossier est dans le dossier
  supprimé de la boutique, tout en gardant une véritable autre édition locale
  installée ailleurs. `Library::migrate_installations`
  (`src/config/library.rs`) répare les configurations existantes : l'édition
  locale factice qui partage l'exécutable de l'édition de boutique installée
  est retirée et l'édition active bascule sur la boutique. Les notes, favoris,
  temps de jeu, sessions et sauvegardes sont conservés. Tests :
  `desinstaller_ne_transforme_pas_un_jeu_epic_en_jeu_local`,
  `adopter_un_jeu_cree_une_fiche_sans_perdre_les_donnees`,
  `desinstaller_garde_la_fiche_et_les_donnees_utilisateur`,
  `desinstaller_bascule_vers_une_autre_edition_installee` et, côté cœur,
  `la_migration_retire_l_edition_locale_factice_d_un_jeu_de_boutique`.
- **Onglet Disque déplacé et carte Stockage fusionnée** (`92f9826`,
  `2f2f46d`, `33dd963`) : tout le code de l'onglet Disque vit dans
  `quark/src/views/storage.rs` (les aides de mise en page restent dans
  `settings.rs` avec une visibilité `pub(crate)`). La vue par disque et
  l'entretien sont réunis dans une carte `storage` « Stockage » avec deux
  sections, Vue par disque et Entretien, et deux boutons d'en-tête
  (`settings.maint.refresh` et `settings.disk.rescan`). Les identifiants de
  widgets (`settings.maint.orphan.N`, `settings.maint.cache.N`,
  `storage.threshold.minus/plus`, `storage.game.*`, `storage.suggest.*`,
  `storage.archive.*`) et toutes les actions sont inchangés ; les cartes Jeux,
  Suggestions, Archives et Doublons restent séparées. Trois clés ont été
  ajoutées dans les six langues (`storage.title`, `storage.hint`,
  `storage.diskSection`). La recherche des réglages et la palette utilisent
  les nouvelles définitions de cartes ; test
  `l_onglet_disque_regroupe_stockage_et_entretien`.
- **Captures et données de démonstration** (`7964ceb`, `7cb6758`) : vues
  `settings-disk` et `settings-crash` alimentées par des données de
  démonstration réalistes (`seed_demo_storage`, `seed_demo_crash` dans
  `quark/src/main.rs`) ; nouvelle vue `settings-crash` dans l'aide `--render`
  et dans `tools/visual-captures.sh` ; largeur des boutons de Crash Doctor
  ajustée à leur libellé. `tools/readme-screenshots.sh` produit en plus
  `themes.png`, `theme-editor.png`, `storage.png` (1440×1500 pour montrer la
  carte complète) et `crash-doctor.png` ; les captures du README, les captures
  anglaises/françaises du wiki et les images WebP du site sont régénérées.
- **Documentation et version** (`8687f97`, `3e86d04`) : version 4.3.0 dans
  `Cargo.toml`, les lockfiles, le README, `quark/README.md`, le site et
  l'API `--version` ; `CHANGELOG.md` et `docs/release-notes.md` (anglais)
  réécrits pour la 4.3.0 ; README et wiki (Home, Settings, Themes and
  appearance) mis à jour ; entrée 4.3.0 ajoutée aux métadonnées Flatpak en
  conservant l'historique 4.2.0 ; `docs/plan-4.3.md` et
  `docs/roadmap-suite-native.md` marquent les lots 1 et 4 livrés et le reste
  à faire ; recette Flatpak épinglée sur `4b00092` (commit `85fa3c0`).
- **Correctifs d'audit** (`4b00092`) : précision de la documentation sur Crash
  Doctor et la réparation au chargement, correction du mot-clé `actualiser`
  avec assertion de test, suppression des deux clés de langue mortes.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `./tools/ci-rust-checks.sh` (avant et après les correctifs d'audit) | vert : fmt, Clippy `-D warnings`, 788 tests cœur passés et 5 ignorés (793), + 2 `critical_flows` et 6 `gog_cloud_e2e`, 247 tests natifs passés et 1 ignoré (HLS réseau réel) |
| `./tools/check-version.sh` | `Version alignée : 4.3.0` |
| `./tools/check-flatpak.sh` | vert après chaque épinglage (`33dd963` puis `4b00092`) : manifeste, sources Cargo, metainfo, desktop et icône cohérents ; valideurs externes absents, signalés |
| Clés des six langues | 1767 clés identiques, tri ASCII, JSON valide |
| `tools/visual-captures.sh quark/target/debug/quark /tmp/ui-shots` | toutes les vues rendues, dont `settings-crash` |
| `tools/readme-screenshots.sh quark/target/debug/quark` | 19 captures README écrites, dont `themes`, `theme-editor`, `storage` et `crash-doctor` |
| Rendu hors écran inspecté | `settings-disk` (1440×1500) : carte Stockage, deux disques, alerte de seuil, entretien et cartes séparées ; `settings-crash` : historique, diagnostic, correctifs lisibles sans troncature ; `settings-themes`, `theme-editor`, `docs/images/settings-en.png` |

## Publication

- CI `main` verte sur `440bc73` : runs `52824227502` (Rust), `52824227668`
  (flatpak), `52824227590` (perf), `52824227566` (visual), `52824227654`
  (pages) et `52824227724` (wiki).
- Tag `v4.3.0` créé sur `440bc73` puis poussé (tag léger, non déplacé
  ensuite). Workflow `release` (run `52831858823`) vert : job `test` du
  2026-12-30T20:17:22Z au 2026-12-30T20:25:21Z, job `build` du
  20:25:29Z au 20:34:32Z. Release publiée le 2026-12-30T20:34:21Z :
  https://github.com/Matheotaku4/Quark/releases/tag/v4.3.0 (non brouillon,
  pas une pré-release, 12 assets, corps identique à `docs/release-notes.md` à
  un saut de ligne final près).
- `sha256sum -c` sur les fichiers téléchargés : 4/4 OK (archive, `.deb`,
  AppImage, Flatpak).
- Signatures minisign vérifiées avec `assets/minisign.pub` (minisign 0.12) :
  les 4 signatures et leurs commentaires de confiance sont valides.
- `quark --version` : `Quark 4.3.0` pour l'archive extraite, le `.deb` extrait
  (`Package: quark`, `Version: 4.3.0`) et l'AppImage (`APPIMAGE_EXTRACT_AND_RUN=1`).
  Pour le Flatpak, l'étape `Flatpak` du workflow `release` a exécuté
  `flatpak run io.github.matheotaku4.quark --version` avec succès avant de
  signer et publier le bundle ; `flatpak` est absent de ce conteneur.
- Sommes AUR `quark-bin` mises à jour depuis les assets publiés (`0b4cb12`) :
  archive
  `bab410db6628980a75dc22742ff0cd17dfbfb580cdc0731da811bcb9e638df31`,
  `LICENSE`
  `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b`
  (inchangée) ; `tools/check-version.sh` reste vert.
- Recette Flatpak épinglée sur `4b00092` dans le tag ; `tools/check-flatpak.sh`
  vert et workflow `flatpak` vert sur `440bc73` (construction complète et lints
  Flathub).
- Les commits postérieurs au tag (`0b4cb12` pour les sommes AUR, puis celui de
  cette fiche) sont sur `main` uniquement : le tag `v4.3.0` n'a pas été
  déplacé ; les binaires publiés sont construits depuis `440bc73`.
- La fiche de vérification versionnée dans le tag `v4.3.0` (`440bc73`) décrit
  l'état **avant** la publication (tag et release annoncés comme à faire) ;
  la version à jour est celle de `main`. Le tag reste immuable.

## Limites et risques restants

- Aucun vrai serveur graphique ni test de clic réel : les vérifications
  visuelles sont des rendus hors écran. La désinstallation Epic Games / GOG
  est couverte par des tests unitaires (adoption, désinstallation, migration)
  mais n'a pas été rejouée avec un vrai compte ni un vrai téléchargement de
  boutique dans ce conteneur.
- Un jeu déjà désinstallé en 4.2 et resté en local n'est réparé au chargement
  que si la fiche de boutique est encore marquée installée ; sinon l'entrée
  locale doit être retirée à la main ou le jeu réadopté. La désinstallation
  d'un jeu depuis Quark 4.3 ne recrée plus le problème.
- Lots 2 et 3 du plan 4.3 non livrés : export/import JSON d'un thème, export
  CSS et conversion du CSS existant, retour au thème précédent, sélecteur de
  couleur visuel, passe complète sur les couleurs codées en dur des thèmes
  clairs. Les thèmes clairs personnalisés sont pris en charge mais quelques
  couleurs fixes peuvent rester à ajuster.
- Publication externe : AUR `quark-bin` est prêt (sommes et `.SRCINFO` à jour
  dans `0b4cb12`) mais n'est pas envoyé au dépôt AUR (compte et clé SSH
  mainteneur requis) ; la recette Flatpak est prête et testée mais aucune
  soumission Flathub n'est faite.
- Flatpak absent de ce conteneur : le bundle publié a été installé et lancé
  uniquement dans le workflow `release` ; il n'a pas été réinstallé ici.
- Limites d'interface déjà ouvertes : AT-SPI non implémenté, raccourci global
  Wayland limité au focus, XIM X11 absent, scaling fractionnaire Wayland
  logiciel, presse-papiers Wayland écrit en un seul bloc bloquant, CSS limité
  aux variables documentées.
