# Vérification de Quark 3.6.3

Date : 2026-12-22. Périmètre : test de bout en bout du cloud GOG avec le vrai
binaire `gogdl` (gogdl-quarked 0.1.1), capture de référence du panneau de
réglages d'un jeu, CI et documentation. Version de stabilisation : aucune
nouvelle fonction visible.

## Changements couverts

- **Test de bout en bout du cloud GOG.** `tests/gog_cloud_e2e.rs` lance le vrai
  binaire `gogdl` (variable `QUARK_TEST_GOGDL`, test rendu sans vérification
  quand elle est absente) contre un faux serveur GOG local écrit avec
  `std::net::TcpListener`, un fil par connexion, sans nouvelle dépendance.
  Fausse session de jetons factices pointée par `GOGDL_QUARKED_AUTH`, adresses
  locales pointées par `GOGDL_QUARKED_TEST_ENDPOINTS` ; les variables passent
  par un utilitaire de test et un verrou global (édition 2024). Tous les
  scénarios passent par `cloud_saves::sync` / `sync_with` et `GogAdapter`.
- **gogdl-quarked 0.1.1.** `GOGDL_QUARKED_TEST_ENDPOINTS` n'accepte que
  `http://127.0.0.1:<port>`, `http://localhost:<port>` et
  `http://[::1]:<port>` ; toute autre adresse arrête `gogdl` avec le code 2 et
  le message `GOGDL_QUARKED_TEST_ENDPOINTS n'accepte que la boucle locale`,
  avant toute requête, et les redirections vers un hôte non local sont
  refusées. La release `v0.1.1` contient `gogdl-quarked-linux-x86_64` et son
  `.sha256`.
- **Capture `game-settings`.** `ui-tests/ui-screens.txt` et
  `quark-tauri/ui/ui-shot.js` ouvrent les réglages du jeu de démonstration sur
  la section **Compatibilité** (Proton, performances et outils) ;
  `ui-tests/reference/ui/game-settings.png` (1360×860) est la référence.
- **CI et documentation.** Le workflow `rust.yml` télécharge la dernière release
  de gogdl-quarked, vérifie son SHA-256 et lance
  `QUARK_TEST_GOGDL=… cargo test --locked gog_cloud`. `CONTRIBUTING.md`
  documente la commande et l'origine du binaire ; `ARCHITECTURE.md` rappelle
  que `GOGDL_QUARKED_TEST_ENDPOINTS` est réservée aux tests et limitée à la
  boucle locale. Les six langues de la fenêtre Nouveautés annoncent la
  version 3.6.3.

## Couverture du cloud GOG

| Scénario | Test | Résultat |
| --- | --- | --- |
| a. Premier téléchargement | `gog_cloud_premier_telechargement` : fichiers cloud vers dossier local vide, horodatage renvoyé puis réutilisé | vert |
| b. Envoi | `gog_cloud_envoi` : fichier local plus récent, requête PUT reçue, contenu cloud vérifié | vert |
| c. Conflit | `gog_cloud_conflit` : erreur « conflit de sauvegarde GOG », aucun envoi, conflit encore présent avec l'ancien horodatage | vert |
| d. Avant lancement | `gog_cloud_avant_lancement_telechargement_seul` : `--skip-upload`, aucune requête PUT, cloud et fichier local inchangés | vert |
| e. Délai | `gog_cloud_delai_depasse_tue_gogdl` : erreur dans le délai demandé (+ marge de 5 s), aucun processus `gogdl` restant | vert |
| f. Session expirée | `gog_cloud_session_expiree` : 401, erreur claire, jamais « synchronisation terminée » | vert |

Les six scénarios passent avec le binaire gogdl 0.1.1 publié (statique) et
avec le build release local.

## Résultats locaux

| Commande | Résultat |
| --- | --- |
| gogdl-quarked : `cargo fmt --all --check` | OK |
| gogdl-quarked : `cargo clippy --workspace --all-targets --locked -- -D warnings` | OK |
| gogdl-quarked : `cargo test --locked --workspace` | 45 verts (36 unités cœur, auth 1, install 2, saves 2, CLI endpoints 3, doc 1) |
| Release gogdl-quarked `v0.1.1` | workflow Release vert (run 51022625525) ; 2 actifs ; `sha256sum -c` OK ; ELF statique `static-pie` ; `--version` = `0.1.1` ; téléchargement HTTP 200 |
| `QUARK_TEST_GOGDL=… cargo test --locked gog_cloud` | 6 verts |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` | OK |
| `cargo clippy --all-targets --locked -- -D warnings` | OK |
| `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` | OK |
| `cargo test --locked` | 622 verts, 5 ignorés ; `critical_flows` 2 verts ; `gog_cloud_e2e` 6 rendus sans vérification (retour immédiat sans `QUARK_TEST_GOGDL`) |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 45 verts + `security` 1 vert |
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok` |
| `for f in quark-tauri/ui/*.js; … node --check` | OK |
| `node --test ui-tests/*.test.mjs` | 125 verts, dont `frozen-ui` 3 verts |
| Build Tauri debug | OK |
| `tools/ui-screenshots.sh --update --only game-settings` (Xvfb) | référence mise à jour ; image contrôlée visuellement (modale de réglages, section Compatibilité) |
| `tools/ui-screenshots.sh` (Xvfb) | 12/12 identiques, 0 bloc d'écart |
| `tools/check-flatpak.sh` | OK ; `desktop-file-validate`, `appstreamcli` et `flatpak-builder-lint` absents localement |
| `./tools/check-version.sh` | `Version alignée : 3.6.3` après le bump de version (`Version alignée : 3.6.2` avant) |

Les captures Xvfb locales utilisent le sysroot de travail ; la CI `visual`
garde la comparaison de référence sur les runners GitHub.

## Contrôles manuels restants

**État pour la 3.6.3 : non exécutée.** Ces contrôles demandent de vrais comptes
Epic ou GOG, une session graphique réelle ou une seconde machine ; ils ne sont
pas couverts par les tests automatiques et restent ceux de
`docs/verification/3.4.2/README.md`.

1. **Comptes Epic et GOG.** Dans **Réglages → Boutiques & outils**, connecter un
   compte Epic et un compte GOG, vérifier que la bibliothèque se remplit,
   installer un jeu de chaque boutique, lancer le jeu, puis déconnecter chaque
   compte et vérifier qu'aucune session (`gogdl-auth.json`) ne reste.
2. **Sauvegardes cloud, conflit réel.** Synchroniser un jeu sur deux machines,
   modifier la sauvegarde locale sur l'une et la sauvegarde cloud sur l'autre,
   lancer la synchro et vérifier le choix proposé, la création des instantanés
   et la restauration depuis l'onglet **Sauvegardes**.
3. **Succès GOG.** Ouvrir un jeu GOG qui a des succès, vérifier la liste et le
   déblocage après une action en jeu.
4. **Temps de jeu boutique GOG.** Ouvrir la fiche d'un jeu GOG installé et
   vérifier la ligne **Temps de jeu boutique** avec un profil public, puis avec
   un profil privé (la lecture doit répondre dans les deux cas).
5. **Jeu GOG imbriqué.** Installer et lancer un jeu GOG dont le dossier publié
   est imbriqué (par exemple `Pack/Jeu`).
6. **Session graphique réelle.** Lancer Quark dans une vraie session
   X11/Wayland, vérifier l'affichage, les polices et les actions de la fenêtre.
7. **Recherche de sites dans l'interface.** Avec l'extension officielle à jour
   (manifeste 2.0.0 sur Quark 3.5.0), vérifier AstralGames, AnkerGames,
   GameBounty et Online-Fix depuis une connexion grand public, hors VM bloquée
   par Cloudflare ; vérifier aussi le message de vérification de scene.cat.
8. **Release publiée.** Installer l'AppImage, le `.deb` ou le Flatpak sur une
   machine réelle et vérifier le lancement, la mise à jour et les signatures
   minisign avec `minisign -V -p assets/minisign.pub -m <fichier>`.

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| CI GitHub Actions sur `e8f2caf` (commit épinglé et tagué) | Rust, msrv, build (dont Audit des dépendances), visual, flatpak et perf verts ; l'étape « Cloud GOG (vrai gogdl) » a exécuté les 6 tests avec le binaire publié ; visual : `game-settings` identique (0 bloc) |
| Workflow `release` sur `v3.6.3` | run `51028873556` vert : jobs `test` et `build` réussis |
| Release GitHub `v3.6.3` | publiée le 2026-12-22 à 10:21 UTC, non brouillon, non pré-release, 12 assets, https://github.com/Matheotaku4/Quark/releases/tag/v3.6.3 |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign (vérifiées avec `quark::update::verify_signature` et `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.6.3` |
| `.deb` : `Package: quark`, `Version: 3.6.3`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.6.3` |
| AppImage (`APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.6.3` |
| Flatpak | somme et signature vérifiées ; le workflow `release` l'installe et contrôle `flatpak run --version` (job vert) ; bundle non installé localement (Flatpak absent) |
| `tools/update-aur-checksums.sh 3.6.3` | sommes AUR mises à jour depuis la release (archive `3545ef00…`, licence `a6efc91b…`) |

Le manifeste Flatpak est épinglé sur `820af89ae217bcf69663142e21db7d4552d23d4b`
(commit de contenu final 3.6.3) et le tag `v3.6.3` pointe sur
`e8f2cafd1eaf5bf91c0df36374535b7315ffe402`.

## Suites

- Les contrôles manuels de comptes et de session graphique réelle restent ceux
  de `docs/verification/3.4.2/README.md`.
- Le budget d'exécution dynamique demandé par l'audit 3.5.0 reste en place.
