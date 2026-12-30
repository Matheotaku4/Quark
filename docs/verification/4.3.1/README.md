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

Cette version est **publiée** : le tag `v4.3.1` pointe sur `a29b7f2` et la
release GitHub `v4.3.1` contient 12 fichiers (4 archives et 8 fichiers de
somme/signature). La recette Flatpak est épinglée sur `463ac9a` (commit des
correctifs d'audit) ; les sommes AUR ont été mises à jour après la publication.

## Changements couverts

- **Barres de recherche (Wayland)** (`quark/src/wayland.rs`) :
  `update_ime` n'active plus `zwp_text_input_v3` dès que la fenêtre a le focus
  clavier. Le text-input n'est activé que si la fenêtre a le focus **et**
  qu'un champ focalisable est focalisé (`ime_target_focus`), ce qui laisse le
  clavier XKB produire `InputEvent::Text` hors champ (raccourcis `/`, `Ctrl+F`,
  `Ctrl+K` et saisie des recherches). Au changement de champ, le protocole
  reçoit `disable` puis `enable` (`ime_focus` mémorise le champ actif) ; il
  est désactivé quand aucun champ n'a le focus (`ime_plan` / `ImePlan`).
  `pump` appelle `update_ime(ui)` avant `drain_wayland()` pour que la première
  touche après la fermeture d'un champ ne soit pas supprimée par l'ancien
  `ime_enabled`. Tests : `l_ime_n_est_actif_que_pour_un_champ_focalise`,
  `l_ime_change_d_etat_aux_bonnes_transitions` (transitions
  enable/disable/switch) et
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
  `append_anticheat_runtimes`. Une table canonique unique
  (`anticheat_family`, normalisation casse/`_`/`-`/espaces) reconnaît
  `BattlEye_Runtime`, `battle_eye`, `battleye_runtime`,
  `EasyAntiCheat_Runtime`, `easy_anticheat`, `eac_runtime`, `eacruntime` ;
  `is_anticheat_name`, `anticheat_runtime` et `anticheat_env_name` s'appuient
  dessus, donc les alias fonctionnent aussi au lancement et dans l'interface.
  Les doublons de dossier canonique sont écartés (`push_runtime_unique`) et
  `runtime_from_dir` partage la lecture script/version avec `detect_in`.
  `AnticheatMode::Both` inclut le motif `eac_runt` (dossier Heroic
  `eac_runtime`). `resolve_with` déduplique les variables par nom
  (`PROTON_EAC_RUNTIME`, `PROTON_BATTLEYE_RUNTIME`) quand plusieurs motifs ou
  dossiers correspondent, retire le libellé manquant si un alias réussit et
  mentionne Steam, Heroic et Lutris dans l'erreur. Test :
  `reconnait_les_runtimes_anti_triche_de_heroic_et_des_bibliotheques_secondaires`
  (BattlEye dans une racine Steam, EAC dans une bibliothèque secondaire,
  `eac_runtime` et `battleye_runtime` dans un dossier Heroic, alias
  `battle_eye`/`eacruntime` ; 4 runtimes uniques malgré la bibliothèque Steam
  vue deux fois, résolution `Both` avec une seule variable par anti-triche,
  repli sur Heroic sans runtime EAC Steam, puis résolution par les alias).
- **Réglages de jeu** (`quark/src/views/game_settings.rs`,
  `quark/src/views/settings.rs`) : la liste déroulante anti-triche est
  remplacée par deux cases indépendantes `gs.anticheat.battleye` et
  `gs.anticheat.eac`, avec état détecté (`gs.anticheatFound`, chemin du
  runtime) ou non détecté (`gs.anticheatMissing`), hauteur et marges dédiées
  (`ANTICHEAT_FIELD_H`, `ANTICHEAT_ROW_H`, `ANTICHEAT_LABEL_X`,
  `ANTICHEAT_STATUS_X`…). `anticheat_found` passe par l'API canonique
  `proton::anticheat_runtime` ; `compat_anticheat_haystack` couvre les deux
  libellés, les statuts et les noms/chemins des runtimes anti-triche. Les
  runtimes `RuntimeKind::AntiCheat` sont exclus des sélecteurs Proton du jeu
  et des réglages par défaut. Test :
  `les_deux_anti_triche_sont_cherches_et_affiches_independamment` (alias
  `battle_eye`/`eacruntime`, recherche, absence de EAC et absence totale).
  Deux clés ajoutées dans les six langues (1769 clés identiques, triées) :
  `gs.anticheatFound`, `gs.anticheatMissing`.
- **Version et documentation** : `Cargo.toml`, `Cargo.lock`, `quark/Cargo.toml`,
  `quark/Cargo.lock`, `README.md`, `quark/README.md`, `site/index.html`,
  `packaging/aur/quark-bin/PKGBUILD`, `.SRCINFO`, métadonnées Flatpak (entrée
  4.3.1 ajoutée, historique 4.3.0 conservé), `CHANGELOG.md`,
  `docs/release-notes.md`, `wiki/Home.md`, et pages wiki mises à jour pour les
  deux cases indépendantes et la détection Steam/Heroic/Lutris
  (`Proton-Wine-and-Launch-Options.md`, `Troubleshooting.md`,
  `Getting-Started.md`, `Settings.md`).

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `./tools/ci-rust-checks.sh` (avant et après les correctifs d'audit) | vert : fmt, Clippy `-D warnings`, 789 tests cœur passés et 5 ignorés (794), + 2 `critical_flows` et 6 `gog_cloud_e2e`, 251 tests natifs passés et 1 ignoré (HLS réseau réel) après audit |
| `./tools/check-version.sh` | `Version alignée : 4.3.1` |
| `./tools/check-flatpak.sh` | vert avant audit (`94e1589`) puis après réépinglage sur `463ac9a` (commit des correctifs d'audit) : manifeste, sources Cargo, metainfo, desktop et icône cohérents ; valideurs externes absents, signalés |
| Clés des six langues | 1769 clés identiques, tri ASCII, JSON valide |

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté avant la
publication. Scores : SPEC 6/10, DESIGN 5/10, CORRECTNESS 5/10, QUALITY 5/10.
Points corrigés ensuite :

- **Alias anti-triche incohérents** : `is_anticheat_name` reconnaissait
  `battle_eye`, `easy_anticheat` et `eacruntime`, mais `anticheat_runtime`,
  `AnticheatMode::keywords` et l'interface ne cherchaient que `battleye`,
  `easyanticheat` et `eac_runt`. Une table canonique unique
  (`anticheat_family`) sert désormais à la détection, à la résolution
  (`anticheat_runtime`, `anticheat_env_name`) et à l'interface ; les alias
  sont résolus et testés.
- **Ordre de `pump` en Wayland** : `drain_wayland` traduisait une touche avec
  l'ancien `ime_enabled` avant `update_ime`. `pump` synchronise maintenant le
  text-input avant de drainer ; les transitions sont isolées dans `ime_plan`
  et testées.
- **Documentation** : pages wiki restées sur l'ancien choix unique et les
  runtimes exclusivement Steam corrigées ; phrase inexacte des notes de
  version sur la saisie dans un champ focalisé remplacée par une description
  conforme au comportement (le text-input garde la saisie des caractères dans
  un champ focalisé).
- **Qualité et tests** : `runtime_from_dir` partage la lecture
  script/version entre `detect_in` et `detect_anticheat_dir` ; constantes de
  mise en page anti-triche nommées ; test anti-triche complété (nombre exact
  de runtimes uniques, alias) ; test d'interface des deux cases ajouté.

## Publication

- CI `main` verte sur `a29b7f2` : runs `52845045312` (Rust), `52845045408`
  (flatpak), `52845045322` (perf), `52845045319` (visual), `52845045318`
  (pages) et `52845045313` (wiki).
- Tag `v4.3.1` créé sur `a29b7f2` puis poussé (tag léger, non déplacé
  ensuite). Workflow `release` (run `52846558645`) vert : job `test` du
  2026-12-30T21:46:53Z au 2026-12-30T21:52:46Z, job `build` du 21:52:53Z au
  22:01:23Z. Release publiée le 2026-12-30T22:01:15Z :
  https://github.com/Matheotaku4/Quark/releases/tag/v4.3.1 (non brouillon,
  pas une pré-release, 12 assets, corps identique à `docs/release-notes.md` à
  un saut de ligne final près).
- `sha256sum -c` sur les fichiers téléchargés : 4/4 OK (archive, `.deb`,
  AppImage, Flatpak).
- Signatures minisign vérifiées avec `assets/minisign.pub` (minisign 0.12) :
  les 4 signatures et leurs commentaires de confiance sont valides.
- `quark --version` : `Quark 4.3.1` pour l'archive extraite, le `.deb` extrait
  (`Package: quark`, `Version: 4.3.1`) et l'AppImage
  (`APPIMAGE_EXTRACT_AND_RUN=1`). Pour le Flatpak, l'étape `Flatpak` du
  workflow `release` a exécuté `flatpak run io.github.matheotaku4.quark
  --version` avec succès avant de signer et publier le bundle ; `flatpak` est
  absent de ce conteneur.
- Sommes AUR `quark-bin` mises à jour depuis les assets publiés : archive
  `dd7653c540a4ba28c9148727d1897cf4fc028d38f129b700f138caa129adfd65`,
  `LICENSE`
  `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b`
  (inchangée) ; `packaging/aur/quark-bin/README.md` mis à jour pour 4.3.1 ;
  `tools/check-version.sh` reste vert.
- Recette Flatpak épinglée sur `463ac9a` dans le tag ; `tools/check-flatpak.sh`
  vert et workflow `flatpak` vert sur `a29b7f2` (construction complète et
  lints Flathub).
- Les commits postérieurs au tag (sommes AUR, README AUR, cette fiche) sont
  sur `main` uniquement : le tag `v4.3.1` n'a pas été déplacé ; les binaires
  publiés sont construits depuis `a29b7f2`. La fiche versionnée dans le tag
  `v4.3.1` (`a29b7f2`) décrit l'état avant la publication ; la version à jour
  est celle de `main`. Le tag reste immuable.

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
- Paquet AUR : sommes, `.SRCINFO` et README (`packaging/aur/quark-bin/README.md`)
  mis à jour depuis les assets GitHub publiés ; aucun envoi au dépôt AUR
  n'est fait ici (compte et clé SSH mainteneur requis).
