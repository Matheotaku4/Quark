# Vérification de Quark 4.3.0

Date : 2026-12-30. Périmètre : galerie et éditeur visuel de thèmes, carte
Stockage unique et déplacement de l'onglet Disque vers `views/storage.rs`,
correction de la désinstallation Epic Games / GOG, captures, documentation et
préparation de la version 4.3.0.

Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0 ; ni
`flatpak`, ni `desktop-file-validate`, ni `appstreamcli`, ni
`flatpak-builder-lint` n'étaient installés dans ce conteneur. Aucun serveur X
ou Wayland n'est disponible : les contrôles visuels passent par `--render`
hors écran.

Cette version est **préparée mais pas publiée** : aucun tag `v4.3.0`, aucune
release GitHub, aucun bundle Flatpak et aucune mise à jour des sommes AUR n'ont
été effectués. Les sommes AUR restent celles de la 4.2.0 jusqu'à la publication
des assets ; la recette Flatpak est épinglée sur `33dd963` (dernier commit qui
précède l'épinglage, avec la documentation et les captures de la 4.3.0).

## Audit

Un audit indépendant unique `freebuff-auditor` est exécuté après les commits de
code, de documentation, de captures et d'épinglage Flatpak. Ses constats
utiles, les correctifs éventuels et les points laissés de côté sont ajoutés à
cette section dans le commit de mise à jour de la fiche.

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
  à faire ; recette Flatpak épinglée sur `33dd963`.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `./tools/ci-rust-checks.sh` | vert : fmt, Clippy `-D warnings`, 788 tests cœur passés et 5 ignorés (793), + 2 `critical_flows` et 6 `gog_cloud_e2e`, 247 tests natifs passés et 1 ignoré (HLS réseau réel) |
| `./tools/check-version.sh` | `Version alignée : 4.3.0` |
| `./tools/check-flatpak.sh` | vert après l'épinglage : manifeste, sources Cargo, metainfo, desktop et icône cohérents ; valideurs externes absents, signalés |
| Clés des six langues | 1769 clés identiques, tri ASCII, JSON valide |
| `tools/visual-captures.sh quark/target/debug/quark /tmp/ui-shots` | toutes les vues rendues, dont `settings-crash` |
| `tools/readme-screenshots.sh quark/target/debug/quark` | 19 captures README écrites, dont `themes`, `theme-editor`, `storage` et `crash-doctor` |
| Rendu hors écran inspecté | `settings-disk` (1440×1500) : carte Stockage, deux disques, alerte de seuil, entretien et cartes séparées ; `settings-crash` : historique, diagnostic, correctifs lisibles sans troncature ; `settings-themes`, `theme-editor`, `docs/images/settings-en.png` |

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
- AUR `quark-bin` : `pkgver` est passé à 4.3.0 mais les sommes restent celles
  des assets 4.2.0, à mettre à jour après publication. Flatpak : recette
  épinglée sur `33dd963` et cohérente localement, bundle non construit et
  soumission Flathub non effectuée.
- Release non publiée : tag `v4.3.0`, corps de release, assets, signatures et
  contrôle `--version` des paquets restent à faire lors de la publication.
- Limites d'interface déjà ouvertes : AT-SPI non implémenté, raccourci global
  Wayland limité au focus, XIM X11 absent, scaling fractionnaire Wayland
  logiciel, presse-papiers Wayland écrit en un seul bloc bloquant, CSS limité
  aux variables documentées.
