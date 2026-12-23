# Vérification de Quark 3.7.2

Date : 2026-12-23. Périmètre : overlay FPS personnalisable, FPS moyens dans
l'Aperçu, pied de bibliothèque (bouton **+** centré, **Trier par** et
**Regrouper par** de même taille, sélection par clic maintenu puis relâcher),
traductions, dépendance `ammonia`, documentation et publication. Environnement
local : conteneur Linux x86_64, Ubuntu 24.04.5 LTS (Noble), rustc/cargo 1.100.1,
Node.js 24.22.1, sysroot local `.quark-toolchain`. Aucun test sur une autre
distribution, sur SteamOS/Deck réel, sur X11/Wayland réel ni avec un vrai jeu
et le paquet `mangohud` n'a été exécuté.

## Audit

Le rapport complet, les corrections et les risques résiduels sont dans
`docs/audit-3.7.2.md`. Un audit indépendant unique a été exécuté après les
premiers contrôles locaux ; ses constats utiles ont été corrigés et revérifiés
avant le commit de version, sans nouvel audit.

## Changements couverts

- **Overlay FPS.** `FpsOverlayOptions` (`enabled=true`, touche `F8`, position
  `top-left`, taille `16` px, couleur `#00ff00`, fond `0` %) avec validation
  (8 ancres, taille 8–72, couleur hexadécimale, touche limitée aux caractères
  XKB sûrs, repli sur les valeurs par défaut). MangoHud reçoit `MANGOHUD=1` et
  `MANGOHUD_CONFIG` (`fps_only`, `position`, `font_size`, `text_color`,
  `background_alpha`, `text_outline`, `toggle_hud`, `output_folder`,
  `autostart_log=1`, `log_interval=1000`). Les options MangoHud propres au jeu
  gardent le HUD et reçoivent seulement les clés de journal ; des variables
  `MANGOHUD` ou `MANGOHUD_CONFIG` du joueur ne sont jamais écrasées (la
  configuration Quark, dernière dans l'environnement, est la seule modifiée).
- **FPS moyens.** Dossier `~/.local/share/quark/fps-logs/<jeu>/` vidé avant
  chaque partie, journal CSV MangoHud lu à la fin de session (journal principal
  le plus fourni, repli sur `*_summary.csv` colonne `Average FPS`, lignes
  invalides ignorées, 2 M de lignes maximum), moyenne arrondie à 0,1,
  enregistrée dans `PlaySession.fps_avg` (optionnel, omis si vide) puis journaux
  bruts supprimés. `Game::average_fps` calcule la moyenne pondérée par la durée
  avec saturation ; l'Aperçu affiche **FPS moyens** et `GameDto.fpsAvg` expose
  la valeur. La moyenne est enregistrée dans le moniteur de session, à la
  fermeture de Quark (`finalize_sessions`) et par la CLI.
- **Bibliothèque.** Pied de page en grille `minmax(0,1fr) 30px minmax(0,1fr)`
  (36 px au centre en mode Deck) : **+** centré, sélecteurs de largeur et
  hauteur égales. Boutons `role="combobox"`, menus `listbox` ouverts vers le
  haut, options avec `aria-selected` et `aria-activedescendant`. Sélection par
  clic simple ou par `pointerdown`/`pointermove`/`pointerup` (relâcher sur
  l'option), clavier (flèches, Origine/Fin, Entrée, Espace, Échap, Tab), clic
  extérieur et `pointercancel` ferment le menu.
- **Réglages et traductions.** Carte **Overlay FPS** dans Paramètres → Valeurs
  par défaut (activer, touche, position 8 ancres, taille, couleur, opacité du
  fond), mots-clés de recherche, libellés et notes de version dans les six
  langues (fr, en, es, de, pt, ru).
- **Sécurité.** `ammonia` 4.2.6 → 4.2.7 (RUSTSEC-2026-0716) dans les deux
  lockfiles ; l'assainisseur de notes de version n'autorisait déjà pas `math`
  ni `set`.
- **Documentation et captures.** CHANGELOG, notes de version, README, wiki
  (accueil, réglages, options de lancement, bibliothèque), fiche Flatpak, site
  et références visuelles mises à jour.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | vert |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` (cœur) | vert |
| `cargo test --locked` (cœur) | 688 unitaires + 2 `critical_flows` + 6 `gog_cloud_e2e` (sans le binaire réel) + 0 doc-test, 0 échec, 5 ignorés |
| `QUARK_TEST_GOGDL=.quark-toolchain/release-v0.1.1/gogdl-quarked-linux-x86_64 cargo test --locked gog_cloud` | 6/6 verts avec le vrai binaire gogdl |
| `cargo clippy --locked --manifest-path quark-tauri/Cargo.toml --all-targets --all-features -- -D warnings` | vert |
| `cargo test --locked --manifest-path quark-tauri/Cargo.toml` | 48 tests unitaires + 1 test de sécurité, 0 échec |
| `cargo deny check` | vert (advisories, bans, licenses, sources ; avertissement `license-not-encountered` pour `OFL-1.1`, sans effet) |
| `./tools/check-version.sh` | vert (`Version alignée : 3.7.2`) |
| `node --test ui-tests/*.test.mjs` | 136 réussis, 0 échec |
| `./tools/ui-screenshots.sh` (12 écrans) | 12/12 identiques aux références ; 6 références régénérées après contrôle visuel (library, game-history, game-settings, add-dialog, empty-library, settings-defaults), `library-grid` inchangé |
| `./tools/check-flatpak.sh` | vert après épinglage du manifeste sur `c0d09dd` et mise à jour de `ammonia` dans `cargo-sources.json` ; `desktop-file-validate`, `appstreamcli` et `flatpak-builder-lint` absents localement, vérifiés par le workflow CI `flatpak` |
| Build de production Tauri (`cargo build --release --locked --manifest-path quark-tauri/Cargo.toml`) | vert en 3 min 44 s ; binaire `--version` → `Quark 3.7.2` |
| CI GitHub Actions sur `9c13586` (commit épinglé et tagué) | Rust (msrv, build, test, deny), flatpak, visual et perf verts (runs `51448444706`, `51448444715`, `51448444864`, `51448444976`) ; wiki et pages verts sur `c0d09dd` (commit de préparation, runs `51448224085`, `51448224078`) |
| Release GitHub et workflows post-tag | à compléter après publication |

## Scénarios couverts par les tests

| Scénario | Couverture | Résultat |
| --- | --- | --- |
| Valeurs par défaut de l'overlay (activé, F8, 16 px, vert, sans fond, haut gauche) | `fps::tests::l_overlay_par_defaut_est_un_petit_compteur_fps_bascule_par_f8`, `proton::tests::l_overlay_fps_est_actif_par_defaut_et_journalise_la_session` | vert |
| Validation des réglages (position inconnue, taille bornée, couleur invalide, clé avec virgule/`=`) | `fps::tests::les_reglages_invalides_retombent_sur_des_valeurs_sures`, `la_configuration_fps_overlay_se_charge_avec_des_valeurs_sures` | vert |
| Overlay désactivé, variable `MANGOHUD` du joueur, `MANGOHUD_CONFIG` seule | `proton::tests::l_overlay_fps_desactive_ne_touche_pas_a_mangohud`, `les_variables_mangohud_de_l_utilisateur_gardent_la_main`, `une_variable_mangohud_config_seule_desactive_l_overlay` | vert |
| Options MangoHud par jeu + variable `MANGOHUD_CONFIG` du joueur | `proton::tests::les_options_mangohud_du_jeu_recoivent_seulement_le_journal`, `les_options_mangohud_du_jeu_gardent_la_configuration_utilisateur` | vert |
| Journal principal, plusieurs journaux, résumé, lignes invalides, suppression | tests `fps::tests::la_moyenne_utilise_le_journal_principal_le_plus_fourni`, `le_resume_sert_de_repli_et_les_lignes_invalides_sont_ignorees`, `la_fin_de_session_supprime_les_journaux_bruts` | vert |
| Moyenne pondérée, point de contrôle, compatibilité JSON, saturation `u64::MAX` | `fps::tests::la_moyenne_du_jeu_est_ponderee_par_la_duree_des_sessions` | vert |
| Affichage **FPS moyens** dans l'Aperçu | capture `library.png` (« FPS moyens 72 FPS »), test `version-3-7-2.test.mjs` | vert |
| Grille du pied de page, égalité de taille, **+** centré | `version-3-7-2.test.mjs`, captures `library.png`, `game-history.png`, `empty-library.png` | vert |
| Clic, clic maintenu + relâcher, clavier, fermeture (DOM simulé) | exercice du contrôleur `core.js` + `library.js` lors de l'audit (options 5+5, `pointerdown`/`pointermove`/`pointerup`, clic option, `ArrowDown`+`Enter`, `Escape`, clic extérieur) | vert |
| Traductions et notes de version six langues | `version-3-7-2.test.mjs`, `i18n*.test.mjs` | vert |
| Réglages de la carte Overlay FPS | `version-3-7-2.test.mjs` | vert |

## Contrôles manuels restants

**État pour la 3.7.2 : non exécutés.** Ces contrôles demandent un vrai jeu,
une session graphique réelle, une autre distribution ou une machine physique.

1. Lancer un jeu Windows (Proton) et un jeu Vulkan natif avec le paquet
   `mangohud` installé : afficher l'overlay, vérifier la taille par défaut
   (16 px, vert, sans fond, haut gauche), basculer avec F8, modifier touche,
   position, taille, couleur et opacité du fond, vérifier qu'un jeu avec
   options MangoHud garde son HUD tout en enregistrant les FPS moyens.
2. Vérifier le conflit éventuel entre F8 et les raccourcis d'un jeu ou de
   MangoHud.
3. Laisser une session se terminer et vérifier **FPS moyens** dans l'Aperçu,
   la disparition du dossier `fps-logs/<jeu>/` et la valeur enregistrée.
4. Tester les sélecteurs dans WebKitGTK réel (souris, tactile si disponible,
   clavier, lecteur d'écran) et vérifier que le menu s'ouvre vers le haut sans
   être coupé en mode Deck.
5. Session graphique X11/Wayland réelle, distributions CachyOS, Arch, Fedora,
   Flatpak, SteamOS/Steam Deck.
6. Mise à jour intégrée depuis une release 3.7.1 réelle vers 3.7.2 et
   vérification des signatures et paquets sur machine réelle.
7. Jeux lancés directement par Steam (overlay Steam conservé) et jeux OpenGL
   natifs/wined3d sans wrapper `mangohud`.

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| Workflow `release` sur `v3.7.2` | run `51450399616` vert : jobs `test` et `build` réussis (compilation, AppImage, `.deb`, Flatpak, signatures, publication), https://github.com/Matheotaku4/Quark/actions/runs/51450399616 |
| Release GitHub `v3.7.2` | publiée le 2026-12-23 à 22:32:16 UTC, non brouillon, non pré-release, 12 assets, https://github.com/Matheotaku4/Quark/releases/tag/v3.7.2 |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign (vérifiées avec `quark::update::verify_signature` et `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.7.2` |
| `.deb` : `Package: quark`, `Version: 3.7.2`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.7.2` |
| AppImage (`APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.7.2` |
| Flatpak | version vérifiée par l'étape `flatpak run io.github.matheotaku4.quark --version` du workflow `release` (`Quark 3.7.2`) ; localement : SHA-256 et signature minisign valides, pas de runtime Flatpak installé |
| AUR `quark-bin` | `pkgver=3.7.2`, sommes de l'archive publiée (`78f54e0ae0d7bd82469727e7dd73722b9d1c81a3d825adb0898fab30724f2c72`) et de `LICENSE` mises à jour par `tools/update-aur-checksums.sh 3.7.2` ; `tools/check-version.sh` vert ; paquet non publié sur l'AUR |
