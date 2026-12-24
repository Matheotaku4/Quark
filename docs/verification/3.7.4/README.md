# Vérification de Quark 3.7.4

Date : 2026-12-24. Périmètre : suppression du point rouge de l'overlay FPS,
conservation des FPS moyens, nouvel onglet **In game** dans les paramètres
globaux et alignement de la version 3.7.4. Environnement local : conteneur
Linux x86_64, Ubuntu 24.04.5 LTS (Noble), Rust stable 1.100.1, Node.js 24.22.1,
sysroot local `.quark-toolchain`, Xvfb 1280×720 avec llvmpipe. Aucun test sur un
vrai jeu, un GPU réel, SteamOS/Deck ou une session Wayland réelle n'a été
exécuté.

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté avant les commits
de version, sans second audit. Scores rendus : spécification 7/10, conception
6/10, exactitude 7/10, qualité 7/10. Constats et suites donnés :

- **Capture de référence périmée (bloquant de release, corrigé).** Le rendu de
  l'onglet « Valeurs par défaut » montrait encore l'ancienne barre latérale
  sans l'onglet « In game ». La capture a été régénérée après compilation
  locale de Tauri (`./tools/ui-screenshots.sh --update --only settings-defaults`),
  puis comparée : les 12 captures de référence sont identiques. La capture
  anglaise Flathub `assets/screenshots/en/settings-defaults.png` a aussi été
  régénérée (`./tools/flathub-screenshots.sh --only settings-defaults`).
- **Placeholders et statut d'audit dans ce document (corrigé).** La section
  Audit est renseignée, les résultats réels des contrôles sont reportés et les
  limites découvertes par l'audit sont ajoutées ci-dessous.
- **Tests dupliqués entre versions (corrigé).** `ui-tests/version-3-7-4.test.mjs`
  ne garde que l'alignement 3.7.4, les spécificités du point rouge et les
  traductions ; le placement des cartes dans l'onglet In game reste couvert
  par `ui-tests/version-3-6-2.test.mjs` et la carte Overlay FPS par
  `ui-tests/version-3-7-2.test.mjs`.
- **Retrait de l'opacité du fond (décision de produit assumée).** Le champ
  `background_alpha` de l'overlay et son curseur sont retirés car un fond
  opaque couvrirait toute la fenêtre large de 16384 px ; un ancien réglage
  enregistré est ignoré. Le HUD MangoHud complet par jeu garde son opacité.
- **Ancres du centre (limite documentée).** `table_columns=2` fait commencer
  les chiffres au centre de l'écran au lieu de les centrer strictement ; c'est
  le compromis retenu pour sortir le point rouge de l'écran.
- **Libellé MangoHud 0.6.9 (limite documentée).** Sur les ancres gauche et
  droite, le libellé « FPS » réapparaît au-dessus du compteur ; il n'existe
  pas d'option pour le masquer sans `fps_only` sur cette version.
- **Débordement et écrans très larges (limites documentées).** Les ancres de
  droite réservent quatre chiffres : un compteur à cinq chiffres (≥ 10 000 FPS)
  déborde à grande taille de police, et un écran plus large qu'environ
  16 354 px laisserait le point de journalisation réapparaître sur les ancres
  gauche et centre.
- **Sommes AUR (suivi après publication).** Les sommes de l'archive 3.7.4 sont
  mises à jour après le workflow `release`, comme pour les versions
  précédentes.
- **Non retenu pour cette version de maintenance.** Le découpage de
  `tabsDef()` et le déplacement des heuristiques de mise en page MangoHud dans
  un helper dédié sont des refactorings sans défaut fonctionnel identifié ;
  ils restent pour une version ultérieure.

## Changements couverts

- **Overlay FPS (`src/config/settings.rs`, `src/fps.rs`).** La configuration
  MangoHud n'utilise plus `fps_only`. Elle active `fps`, `legacy_layout=0`,
  `frametime=0`, `hud_compact=1`, `table_columns` (2 pour les ancres du centre,
  1 ailleurs), `width=16384`, `offset_x` par position, `fps_text` (espace
  insécable), `hide_fps_superscript=1`, `engine_color` et
  `background_alpha=0.00`. MangoHud dessine son point rouge de journalisation à
  `x + largeur - 15` : la fenêtre large et les décalages le placent hors écran.
  Les clés de journalisation (`output_folder`, `autostart_log=1`,
  `log_interval=1000`) restent ajoutées, donc les FPS moyens restent calculés.
- **Opacité du fond retirée.** Le champ `background_alpha` de
  `FpsOverlayOptions` et le curseur « Opacité du fond » de l'overlay sont
  supprimés : avec une fenêtre large, un fond opaque couvrirait tout l'écran.
  Un ancien champ enregistré est ignoré à la lecture. Le réglage d'opacité du
  fond du HUD MangoHud complet par jeu n'est pas concerné.
- **Réglages (`quark-tauri/ui/settings.js`).** Nouvel onglet `ingame`
  (« In game ») après « Valeurs par défaut » (`defaults`), avec les cartes
  Overlay FPS, Captures d'écran, Notifications et Sauvegardes cloud retirées de
  `defaults`. `STABS` et `SETTINGS_KEYWORDS` sont mis à jour pour la recherche.
- **Documentation et version.** `README.md`, `wiki/Home.md`, `CHANGELOG.md`,
  `docs/release-notes.md`, `site/index.html`, `flatpak/README.md`, les six
  traductions `whatsnew.body`, `flatpak/io.github.matheotaku4.quark.metainfo.xml`,
  les manifestes Cargo/Tauri/AUR et `docs/verification/3.7.4/` sont alignés sur
  3.7.4. `ui-tests/version-3-7-3.test.mjs` devient un test d'historique et
  `ui-tests/version-3-7-4.test.mjs` couvre la nouvelle version et les
  changements.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `node --test ui-tests/*.test.mjs` | 146 réussis, 0 échec |
| `cargo test --locked` (cœur) | 737 unitaires + 2 `critical_flows` + 6 `gog_cloud_e2e` (sans le binaire réel), 0 échec, 5 ignorés |
| `cargo test --locked --manifest-path quark-tauri/Cargo.toml` | non exécuté localement |
| `cargo build --locked --manifest-path quark-tauri/Cargo.toml` (debug, sysroot local) | vert en 2 min 12 s ; binaire `--version` → `Quark 3.7.4` |
| `./tools/ui-screenshots.sh --binary quark-tauri/target/debug/quark-tauri` | 12/12 captures identiques après régénération de `settings-defaults.png` et `settings-appearance.png` |
| `./tools/flathub-screenshots.sh --only settings-defaults --binary quark-tauri/target/debug/quark-tauri` et `--only settings-appearance` | captures anglaises Flathub régénérées (onglet « In game » visible dans la barre latérale) |
| `git diff --check` | vert |
| `cargo clippy --lib --tests --locked -- -D warnings` | vert (cœur avec tests ; Clippy Tauri non exécuté) |
| `cargo fmt --all --check` | vert |
| `node --check quark-tauri/ui/*.js` | vert |
| `./tools/check-version.sh` | vert (`Version alignée : 3.7.4`) |
| `./tools/check-flatpak.sh` | vert après épinglage ; `desktop-file-validate`, `appstreamcli` et `flatpak-builder-lint` absents localement |
| MangoHud 0.8.2 et 0.7.2 sous Xvfb (llvmpipe) | vert : chiffres complets, aucun pixel rouge, journal CSV généré |
| MangoHud 0.6.9 sous Xvfb (llvmpipe) | sans point rouge ; libellé « FPS » au-dessus à gauche/droite |
| MangoHud 0.8.4 | non exécuté : paquet Arch inutilisable ici (glibc 2.43 requise), comportement vérifié par lecture du code source |
| Note | un premier passage de `cargo test --locked --lib` a échoué sur `ludusavi::tests::run_backup_remonte_les_trois_premieres_lignes_derreur` (« Text file busy », os error 26) ; le test isolé et les passages complets suivants sont verts |

## Limites et risques restants

- **Pas de test en jeu réel.** Le rendu a été vérifié avec `glxgears` et une
  application OpenGL noire sous Xvfb/llvmpipe, avec les bibliothèques MangoHud
  0.8.2, 0.7.2 et 0.6.9. Aucun jeu Windows/Proton, aucune carte graphique réelle
  et aucune session Wayland n'ont été testés.
- **MangoHud 0.8.4.** Le code source utilise les mêmes options et le même calcul
  de position que 0.8.2 pour ce mode ; le paquet n'a pas pu être chargé ici.
- **Ancres du centre.** Avec `table_columns=2`, les chiffres commencent au centre
  horizontal de l'écran (léger décalage vers la droite par rapport à un
  centrage strict). MangoHud ne permet pas de centrer autrement sans réafficher
  le point rouge sur les versions stables.
- **MangoHud 0.6.9.** `fps_text` et `hide_fps_superscript` n'existent pas :
  le libellé « FPS » reste visible au-dessus du compteur à gauche et à droite,
  sans point rouge ; au centre il est hors écran.
- **Compteurs à cinq chiffres et écrans très larges.** Les ancres de droite
  réservent quatre chiffres (≥ 10 000 FPS déborde à grande taille de police) ;
  un écran plus large qu'environ 16 354 px laisserait le point de
  journalisation réapparaître sur les ancres gauche et centre.
- **Interface.** La page Paramètres a été rendue dans la WebView Tauri sous
  Xvfb pour les captures de référence (12/12 identiques) et les captures
  anglaises Flathub « Game defaults » et « General » ; aucun clic interactif ni
  test manuel de l'onglet In game n'a été fait hors de ces scènes.
- **AUR.** `PKGBUILD` et `.SRCINFO` portent la version 3.7.4 et les sommes de
  l'archive publiée
  (`6766503f242ff7b92add39a4261e836c553a65b2fbfebd12b5aeeebd3dcdbc20`) et de
  `LICENSE` (`a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b`),
  mises à jour par `tools/update-aur-checksums.sh 3.7.4` (le paquet n'est pas
  encore publié sur l'AUR).
- **Signatures minisign.** Les quatre signatures sont publiées par le workflow
  `release` ; elles n'ont pas été revérifiées localement faute d'outil
  `minisign`/`minisign-verify` dans le conteneur. Les sommes SHA-256 des quatre
  fichiers téléchargés sont vérifiées.

## Checklist

| Élément | Statut | Preuve |
| --- | --- | --- |
| Point rouge de journalisation hors écran | RÉSOLU | `src/config/settings.rs`, tests `fps::tests`, rendu MangoHud 0.8.2/0.7.2 sous Xvfb |
| FPS moyens conservés | RÉSOLU | `autostart_log=1`, journal CSV généré par MangoHud 0.8.2, tests `fps::tests` et `proton::tests` |
| Huit positions, taille 8–72, couleur, F8 | RÉSOLU | `FpsOverlayOptions`, test `les_positions_placent_le_compteur_et_le_point_hors_ecran` |
| Opacité du fond de l'overlay retirée proprement | RÉSOLU | champ et curseur supprimés, test `ui-tests/version-3-7-4.test.mjs` |
| Onglet In game avec les quatre cartes | RÉSOLU | `quark-tauri/ui/settings.js`, `ui-tests/version-3-6-2.test.mjs`, `ui-tests/version-3-7-4.test.mjs` |
| Recherche de réglages et traductions | RÉSOLU | `SETTINGS_KEYWORDS`, `i18n-l10n.js`, tests i18n |
| Version 3.7.4 alignée (manifestes, docs, site, metainfo, AUR) | RÉSOLU | `tools/check-version.sh`, `ui-tests/version-3-7-4.test.mjs` |
| Audit indépendant unique et corrections | RÉSOLU | rapport ci-dessus ; capture de référence et capture Flathub régénérées, tests dédupliqués, limites documentées |
| MangoHud 0.8.4 exécuté | BLOQUÉ | glibc 2.43 requise par le paquet Arch, absente du conteneur |
| Jeu réel, GPU, Wayland, SteamOS | À FAIRE | hors périmètre du conteneur |
| Interface rendue et captures de référence régénérées | RÉSOLU | build Tauri debug local, captures `settings-defaults` et `settings-appearance` (référence et Flathub) régénérées, 12/12 captures identiques |
| Manifeste Flatpak épinglé et cohérent | RÉSOLU | `./tools/check-flatpak.sh` vert après épinglage sur `7fa5161` par `f1b3207` |
| CI `main` (Rust, visual, perf, flatpak, wiki, pages) | RÉSOLU | workflows verts sur `f1b3207` et commits précédents (détails ci-dessous) |
| Push de `main`, tag `v3.7.4`, release GitHub | RÉSOLU | `main` poussé jusqu'au commit de suivi ; tag `v3.7.4` sur `f6f9cf4` ; release publiée le 2026-12-24 à 14:14:12 UTC avec 12 assets |
| Sommes AUR et vérification après publication | RÉSOLU | `tools/update-aur-checksums.sh 3.7.4` ; archive `6766503f242ff7b92add39a4261e836c553a65b2fbfebd12b5aeeebd3dcdbc20`, `LICENSE` `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b` ; `tools/check-version.sh` et `tools/check-flatpak.sh` verts |

## Publication

Publication demandée explicitement par le mainteneur : `main` puis release
3.7.4. Déroulement effectif :

- `6f98440` : commit de préparation 3.7.4 (code, UI, docs, tests, captures de
  référence et Flathub de `settings-defaults`).
- `f6f9cf4` : commit d'épinglage du manifeste Flatpak, tagué `v3.7.4` ; le tag
  déclenche le workflow `release`.
- `main` a avancé après le premier passage de CI : le workflow `visual` a
  échoué sur `settings-appearance` (1 bloc sur 2052 à 25,2 pour une tolérance
  de 24) car la barre latérale n'y montrait pas encore l'onglet « In game ».
  La capture de référence et la capture Flathub anglaises ont été régénérées,
  les URL de captures du metainfo pointées sur `583725c`, puis le manifeste
  ré-épinglé sur `7fa5161` par `f1b3207` ; `./tools/check-flatpak.sh` est
  vert. Le tag `v3.7.4` reste sur `f6f9cf4`, comme pour les versions
  précédentes où le tag précède le commit de suivi post-publication.

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| Workflow `release` sur `v3.7.4` | run `51599542264` vert du 2026-12-24 13:57:31 au 14:14:18 UTC : jobs `test` et `build` réussis (compilation, AppImage, `.deb`, Flatpak, signatures, publication), https://github.com/Matheotaku4/Quark/actions/runs/51599542264 |
| Release GitHub `v3.7.4` | publiée le 2026-12-24 à 14:14:12 UTC, non brouillon, non pré-release, 12 assets, https://github.com/Matheotaku4/Quark/releases/tag/v3.7.4 |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign | non revérifiées localement (outil absent) ; produites et publiées par le workflow |
| Workflows `main` sur `f1b3207` | Rust `51600125524` vert, visual `51600125422` vert, perf `51600125506` vert, flatpak `51600125578` vert ; wiki `51599407722` et pages `51599407705` verts (sur `f6f9cf4`) |
| `tools/update-aur-checksums.sh 3.7.4` | vert : archive `6766503f242ff7b92add39a4261e836c553a65b2fbfebd12b5aeeebd3dcdbc20`, `LICENSE` `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b` |
| `./tools/check-version.sh` et `./tools/check-flatpak.sh` après sommes AUR | verts |
