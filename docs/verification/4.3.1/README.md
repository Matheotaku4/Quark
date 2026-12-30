# Vérification de Quark 4.3.1

Date : 2026-12-30. Périmètre : correction des barres de recherche (saisie
Wayland `zwp_text_input_v3`), reconnaissance des runtimes anti-triche comme
dans Heroic (bibliothèques Steam secondaires, dossiers Heroic et Lutris),
cases BattlEye / EasyAntiCheat indépendantes dans les réglages de jeu, et
publication de la version 4.3.1.

Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0 ; ni
`flatpak`, ni `desktop-file-validate`, ni `appstreamcli`, ni
`flatpak-builder-lint` n'étaient installés. Aucun serveur X ou Wayland, ni
`xvfb` ni `xdotool` : aucune session graphique réelle n'a pu être lancée.

État : modifications de code et de documentation prêtes pour l'audit ; la
publication reste à faire.

## Changements couverts

- **Barres de recherche (Wayland)** (`quark/src/wayland.rs`) :
  `update_ime` n'active plus `zwp_text_input_v3` dès que la fenêtre a le focus
  clavier. Le text-input n'est activé que si la fenêtre a le focus **et**
  qu'un champ focalisable est focalisé (`ime_target_focus`), ce qui laisse le
  clavier XKB produire `InputEvent::Text` hors champ (raccourcis `/`, `Ctrl+F`,
  `Ctrl+K` et saisie des recherches). Au changement de champ, le protocole
  reçoit `disable` puis `enable` (`ime_focus` mémorise le champ actif) ; il
  est désactivé quand aucun champ n'a le focus. Tests :
  `l_ime_n_est_actif_que_pour_un_champ_focalise` (règle de focus) et
  `les_recherches_de_la_bibliotheque_et_des_reglages_recoivent_la_saisie`
  (`quark/src/app.rs` : clic sur `lib.search`, événement touche + texte,
  filtrage sur `alpha`, puis `settings.search` avec `theme`).
- **Détection des runtimes anti-triche** (`src/proton.rs`,
  `src/config/types.rs`) : `detect_runtimes` ajoute les dossiers anti-triche
  trouvés dans chaque bibliothèque Steam de `steamlib::libraries()`
  (`libraryfolders.vdf`, `steamapps/common`) et dans les dossiers de runtimes
  Heroic (`~/.config/heroic/tools/runtimes`, Flatpak, Snap,
  `XDG_CONFIG_HOME`) et Lutris (`~/.local/share/lutris/runtime`, Flatpak,
  `XDG_DATA_HOME`) via `extra_anticheat_roots`, `detect_anticheat_dir` et
  `append_anticheat_runtimes`. `is_anticheat_name` reconnaît aussi
  `battle_eye`, `easy_anticheat` et `eacruntime`. Les doublons de dossier
  canonique sont écartés (`push_runtime_unique`).
  `AnticheatMode::Both` inclut le motif `eac_runt` (dossier Heroic
  `eac_runtime`). `resolve_with` déduplique les variables par nom
  (`PROTON_EAC_RUNTIME`, `PROTON_BATTLEYE_RUNTIME`) quand plusieurs motifs ou
  dossiers correspondent, retire le libellé manquant si un alias réussit et
  mentionne Steam, Heroic et Lutris dans l'erreur. Test :
  `reconnait_les_runtimes_anti_triche_de_heroic_et_des_bibliotheques_secondaires`
  (BattlEye dans une racine Steam, EAC dans une bibliothèque secondaire,
  `eac_runtime` et `battleye_runtime` dans un dossier Heroic ; résolution
  `Both` avec une seule variable par anti-triche, puis repli sur Heroic sans
  runtime EAC Steam).
- **Réglages de jeu** (`quark/src/views/game_settings.rs`,
  `quark/src/views/settings.rs`) : la liste déroulante anti-triche est
  remplacée par deux cases indépendantes `gs.anticheat.battleye` et
  `gs.anticheat.eac`, avec état détecté (`gs.anticheatFound`, chemin du
  runtime) ou non détecté (`gs.anticheatMissing`), hauteur dédiée
  `ANTICHEAT_FIELD_H` et recherche mise à jour
  (`compat_anticheat_haystack`). Les runtimes `RuntimeKind::AntiCheat` sont
  exclus des sélecteurs Proton du jeu et des réglages par défaut. Deux clés
  ajoutées dans les six langues (1769 clés identiques, triées) :
  `gs.anticheatFound`, `gs.anticheatMissing`.
- **Version et documentation** : `Cargo.toml`, `Cargo.lock`, `quark/Cargo.toml`,
  `quark/Cargo.lock`, `README.md`, `quark/README.md`, `site/index.html`,
  `packaging/aur/quark-bin/PKGBUILD`, `.SRCINFO`, métadonnées Flatpak (entrée
  4.3.1 ajoutée, historique 4.3.0 conservé), `CHANGELOG.md`,
  `docs/release-notes.md`, `wiki/Home.md`.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `./tools/ci-rust-checks.sh` | vert : fmt, Clippy `-D warnings`, 789 tests cœur passés et 5 ignorés (794), + 2 `critical_flows` et 6 `gog_cloud_e2e`, 249 tests natifs passés et 1 ignoré (HLS réseau réel) |
| `./tools/check-version.sh` | `Version alignée : 4.3.1` |
| `./tools/check-flatpak.sh` | vert après épinglage de la recette Flatpak sur `94e1589` (commit de préparation 4.3.1) : manifeste, sources Cargo, metainfo, desktop et icône cohérents ; valideurs externes absents, signalés |
| Clés des six langues | 1769 clés identiques, tri ASCII, JSON valide |

## Audit

Audit indépendant unique `freebuff-auditor` à exécuter avant la publication.

## Publication

Publication à faire : commit sur `main`, CI verte, tag `v4.3.1`, workflow
`release`, vérification des 12 assets, signatures et sommes AUR, puis mise à
jour de cette fiche.

## Limites et risques restants

- Aucun serveur graphique dans ce conteneur : la correction Wayland est
  établie par la spécification `zwp_text_input_v3`, la lecture de `press_key`
  et les tests unitaires, pas par une saisie réelle dans un compositeur. Le
  chemin X11 n'a pas été modifié.
- Les dossiers de runtimes Heroic et Lutris scannés sont leurs emplacements
  par défaut ; un dossier personnalisé configuré dans ces lanceurs n'est pas
  détecté. La détection des bibliothèques Steam secondaires dépend de
  `steamlib::libraries()` (`libraryfolders.vdf`).
- Les valideurs Flatpak externes (`desktop-file-validate`, `appstreamcli`,
  `flatpak-builder-lint`) et `flatpak` sont absents de ce conteneur ; le
  workflow CI `flatpak` et le workflow `release` couvrent ces contrôles.
- Paquet AUR : sommes et `.SRCINFO` mis à jour après la publication depuis
  les assets GitHub ; aucun envoi au dépôt AUR n'est fait ici.
