# Vérification de Quark 4.3.4

Date : 2026-12-31. Périmètre : correction de la détection des runtimes
anti-triche installés par Steam et de la saisie Wayland/KDE, puis publication
de la version 4.3.4.

Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0, VM
partagée à 4 cœurs. Ni `flatpak`, ni `desktop-file-validate`, ni
`appstreamcli`, ni `flatpak-builder-lint`, ni `makepkg`, ni serveur X ou
Wayland, ni `weston`, ni `xvfb`, ni `xdotool`. `libxkbcommon0` est absent du
conteneur : pour exécuter le test XKB local, la bibliothèque 1.6.0 d'Ubuntu
24.04 a été extraite dans `/tmp` et chargée avec `LD_LIBRARY_PATH` uniquement
pour les tests ; sans elle, le test est ignoré.

Statut : version 4.3.4 en préparation avant publication. Cette fiche versionnée
dans le tag décrit l'état avant la publication ; la version à jour est celle de
`main`.

## Changements couverts

### Détection des runtimes anti-triche Steam (`src/proton.rs`)

- Le dossier `steamapps/common/Proton EasyAntiCheat Runtime` installé par
  Steam ne contient que `v2/` à sa racine (bibliothèques
  `v2/lib64/easyanticheat_x64.dll` et `.so`). Le dossier
  `steamapps/common/Proton BattlEye Runtime` contient `BEClient.so`,
  `BEClient_x64.so` et `v1/` (`v1/lib64/wine/beclient*.dll`). Aucun des deux
  n'a de fichier `version` ni `compatibilitytool.vdf` à la racine.
- `has_runtime_content` exigeait auparavant un marqueur à la racine (`version`,
  `compatibilitytool.vdf`, `BattlEye`, `EasyAntiCheat`, `BEService`,
  `EACLauncher`). Les deux dossiers officiels étaient donc ignorés et
  l'interface affichait « non détecté ». Les tests existants passaient car
  leur fixture créait un sous-dossier `BattlEye`/`EasyAntiCheat` à la racine.
- Correction : `is_anticheat_marker` reconnaît aussi `BEClient` et
  `contains_anticheat_marker` parcourt jusqu'à quatre niveaux sous le dossier
  anti-triche, avec un budget de 20 000 entrées et sans suivre les liens
  symboliques de dossier. Les fichiers `version` et `compatibilitytool.vdf`
  restent acceptés à la racine. Les dossiers vides ou sans marqueur restent
  ignorés.
- Tests : `reconnait_les_runtimes_anti_triche_installes_par_steam` reproduit
  les deux arborescences officielles (EAC dans la bibliothèque principale,
  BattlEye dans une bibliothèque secondaire) et vérifie `anticheat_runtime`
  pour chaque famille ;
  `un_dossier_anti_triche_vide_ou_sans_contenu_reconnu_est_ignore` vérifie
  qu'un dossier avec `v2/lib64/notes.txt` ou un `v1/` vide reste ignoré.

### Saisie Wayland/KDE (`quark/src/wayland.rs`)

- Sur Wayland, dès qu'un champ a le focus, `update_ime` active
  `zwp_text_input_v3`. `press_key` ignorait alors toutes les touches
  imprimables XKB, en supposant que le texte arriverait par `commit_string`.
- Le protocole ne fonctionne pas ainsi : le compositeur n'envoie
  `commit_string` que pour les touches consommées par un moteur de saisie
  (fcitx5, IBus) ; les autres touches arrivent par `wl_keyboard`. Sur KDE
  Plasma sans moteur de saisie actif (cas signalé par l'utilisateur, session
  `wayland KDE`), aucun caractère n'arrivait dans les champs.
- Correction : suppression du filtre qui jetait les caractères XKB quand
  `ime_enabled` est vrai. Le clavier XKB produit toujours le texte et les
  raccourcis ; `commit_string`, `delete_surrounding_text`, la pré-édition et
  la répétition de touche restent traités. `update_ime` conserve l'activation
  seulement pour un champ focalisé.
- Test : `le_clavier_xkb_ecrit_dans_un_champ_meme_quand_le_text_input_est_actif`
  charge un keymap XKB autonome, force `ime_enabled = true`, envoie la touche
  `A` (evdev 30) et vérifie qu'un `InputEvent::Text("a")` et un
  `InputEvent::Key(Key::Char('a'))` sont émis. Avec l'ancien filtre,
  `press_key` retournait avant ce point et aucun événement n'était émis.

### Version, distribution et documentation

- `tools/bump-version.sh 4.3.4` : `Cargo.toml`, `quark/Cargo.toml`, les deux
  `Cargo.lock`, README, `quark/README.md`, `site/index.html`, AUR
  (`PKGBUILD`, `.SRCINFO`, sommes `SKIP` avant publication) et entrée
  `<release version="4.3.4">` du metainfo Flatpak.
- `CHANGELOG.md` (section 4.3.4), `docs/release-notes.md` (corps de la release
  GitHub, en anglais), metainfo Flatpak, `whatsnew.body` dans les six langues,
  `wiki/Home.md`, README, site et `packaging/aur/quark-bin/README.md` mis à
  jour. Les captures du metainfo restent celles de 4.3.2 (aucun changement
  d'interface).
- La recette Flatpak `flatpak/io.github.matheotaku4.quark.yml` est épinglée
  sur le commit de contenu 4.3.4, puis le tag `v4.3.4` est posé sur le commit
  d'épinglage. Aucune dépendance Cargo n'a changé : `cargo-sources.json` est
  inchangé.
- CI : `libxkbcommon0` est ajouté aux dépendances des jobs de test
  (`.github/workflows/rust.yml` et `.github/workflows/release.yml`) pour que
  le test XKB Wayland s'exécute au lieu d'être ignoré.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark/Cargo.toml --check` | verts |
| `cargo clippy --all-targets --all-features --locked -- -D warnings` (cœur) | vert |
| `cargo clippy --manifest-path quark/Cargo.toml --all-targets --locked -- -D warnings` | vert |
| `cargo test --locked` (cœur) | 819 passés, 5 ignorés (824), plus 2 `critical_flows` et 6 `gog_cloud_e2e` |
| `cargo test --manifest-path quark/Cargo.toml --locked` (natif) | 274 passés, 1 ignoré (275 ; HLS réseau réel), `libxkbcommon.so.0` 1.6.0 chargée depuis `/tmp/xkblib` |
| `./tools/check-version.sh` | `Version alignée : 4.3.4` (note sommes AUR `SKIP` avant publication) |
| `./tools/perf-budget.sh quark/target/release/quark` | `Budget de performance respecté.` : 11 scénarios verts, meilleur de trois essais par scénario (`realistic` 2,89 ms / p95 3,59 ms / 59,7 Mo ; `customize` 6,41 ms ; `themes` 3,24 ms) ; mesure faite avant le refactor d'audit, sans changement de rendu |
| `cargo build --release --locked --manifest-path quark/Cargo.toml` | terminé (code 0) avant le refactor d'audit ; le CI de release reconstruit le binaire final depuis le tag |
| `./quark/target/release/quark --version` | `Quark 4.3.4` |
| Clés des six langues | 1 420 clés identiques, non vides, triées en ordre ASCII, JSON valide |
| `git diff --check` | vert |

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté avant la
publication. Scores : SPEC 7/10, DESIGN 7/10, CORRECTNESS 6/10, QUALITY 7/10.
Points corrigés ensuite :

- **CI et test XKB** : `libxkbcommon0` ajouté aux jobs de test de `rust.yml`
  et de `release.yml` ; sans cette bibliothèque, le test Wayland est ignoré.
- **Détection anti-triche** (`src/proton.rs`) : une seule fonction de
  normalisation (`normalize_name`) et une seule table de famille
  (`anticheat_family_normalized`) servent désormais aux noms de dossiers et
  aux marqueurs ; `has_runtime_content` fait un seul parcours borné de la
  racine (fichiers `version`/`compatibilitytool.vdf` et marqueurs).
- **Documentation** : la puce de distribution du `CHANGELOG.md` ne présente
  plus les sommes AUR comme déjà mises à jour avant la publication ; la fiche
  de vérification est complétée après la publication sur `main`.

Points non retenus ou limites acceptées : la publication (tag, workflow
release, assets, sommes AUR, `check-flatpak.sh` après épinglage) n'était pas
faite au moment de l'audit ; elle est décrite dans la version de cette fiche
sur `main`. Aucun serveur graphique n'est disponible dans le conteneur : la
session KDE Wayland réelle n'a pas été testée en direct.

## Publication

La publication est effectuée après l'audit et l'épinglage : le tag `v4.3.4`
est poussé sur le commit d'épinglage, le workflow `release` construit les 12
assets, puis `tools/update-aur-checksums.sh 4.3.4` remplace les sommes `SKIP`.
Les relevés exacts (identifiants de workflows, heures, sommes, vérifications
des assets) sont reportés dans la version de cette fiche sur `main`.

La recette Flatpak est vérifiée par `./tools/check-flatpak.sh` après
l'épinglage sur le commit de contenu ; une fois le tag créé, le script
contrôle aussi que le commit épinglé appartient à l'historique du tag et que
les fichiers de construction sont identiques.

## Limites et risques restants

- Aucun serveur graphique dans ce conteneur : la session KDE Wayland réelle
  n'a pas été testée en direct ; le test unitaire reproduit le flux
  `wl_keyboard` + XKB avec le text-input activé et sans `commit_string`. Le
  chemin X11 n'a pas été revalidé bout en bout.
- `libxkbcommon0` n'est pas installé dans le conteneur : le test Wayland a été
  exécuté avec la bibliothèque Ubuntu 24.04 extraite dans `/tmp`
  (`LD_LIBRARY_PATH`) ; dans les environnements sans cette bibliothèque, le
  test est ignoré plutôt que mis en échec.
- Les valideurs Flatpak externes, `flatpak`, `makepkg` et un serveur
  d'affichage sont absents ; les workflows CI `flatpak`, `perf`, `rust` et
  `release` couvrent ces contrôles.
- AUR et Flathub ne sont pas publiés par ce dépôt : paquet `quark-bin` préparé
  (sommes, `.SRCINFO`, README) et recette Flathub épinglée et vérifiée par
  `tools/check-flatpak.sh`, sans envoi amont.
