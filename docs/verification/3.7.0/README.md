# Vérification de Quark 3.7.0

Date : 2026-12-22. Périmètre : stabilisation (sauvegardes cloud, récupération,
sécurité, migrations, processus, mises à jour, documentation et publication).
Environnement local : conteneur Linux x86_64, Ubuntu 24.04.5 LTS (Noble),
rustc/cargo 1.100.1, Node.js 24.22.1, sysroot local `.quark-toolchain`. Aucun
test sur une autre distribution, sur SteamOS/Deck réel, sur X11/Wayland réel ou
avec de vrais comptes Epic/GOG n'a été exécuté.

## Audit

Le rapport d'audit complet, les corrections et les risques résiduels sont dans
`docs/audit-3.7.0.md`. Aucun problème CRITICAL n'a été identifié ; tous les
problèmes HIGH et les MEDIUM à risque réel ont été corrigés, les MEDIUM/LOW
reportés sont documentés.

## Changements couverts

- **Sauvegardes cloud.** Restauration atomique avec échange par renommage,
  remise en état, nettoyage des résidus ; verrou commun aux synchros et
  restaurations ; validation de la cible GOG ; instantanés GOG avant toute
  synchro pouvant télécharger (manuelle, de fond, après installation, avant
  lancement).
- **Installations et processus.** Récupération des installations interrompues au
  démarrage ; suppression du PID Ludusavi obsolète ; drainage borné des sorties
  et arrêt du groupe résiduel pour l'installateur, les scripts avant lancement
  et les commandes fournisseur ; vérification `--version` bornée à 10 s ;
  récolte de `xdg-open`.
- **Données locales.** Erreurs de `credentials.json` propagées et secrets
  conservés si l'écriture échoue ; migration `save_root` idempotente ;
  sauvegarde d'héritage unique et `0600` ; profils bornés, atomiques, privés et
  sans variables sensibles ; sommes de sessions saturantes.
- **Sécurité.** Validation des URL publiques et des couvertures ; hôte de mise
  à jour HTTPS strict ; CSP avec `object-src 'none'`, `base-uri 'self'`,
  `frame-ancestors 'none'`, `form-action 'none'` ; identifiant de jeu non
  modifiable par patch brut.
- **Écritures atomiques.** Registre Epic (refus d'un fichier corrompu, verrou,
  temporaire unique, `fsync`), manifeste GOG `goggame-<id>.info`, cache
  d'extensions.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | vert |
| `cargo clippy --all-targets --locked -- -D warnings` (cœur) | vert |
| `cargo test --locked` (cœur) | 636 unitaires + 2 `critical_flows` + 6 `gog_cloud_e2e`, 0 échec, 5 ignorés (dont test réseau réel) |
| `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` | vert |
| `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` | vert |
| `cargo test --locked --manifest-path quark-tauri/Cargo.toml` | 48 unitaires + 1 test de sécurité, 0 échec |
| `QUARK_TEST_GOGDL=.quark-toolchain/release-v0.1.1/gogdl-quarked-linux-x86_64 cargo test --locked gog_cloud` | 6/6 verts avec le vrai binaire gogdl (SHA-256 vérifié) |
| `cargo deny check` | vert (advisories, bans, licences, sources) |
| `./tools/check-version.sh` | vert (`Version alignée : 3.7.0`) |
| `node --check quark-tauri/ui/*.js` | vert |
| `node --test ui-tests/*.test.mjs` | 126 réussis, 0 échec |
| Build de production Tauri (`cargo build --release --locked --manifest-path quark-tauri/Cargo.toml`) | vert en 10 min 49 s ; binaire `quark-tauri --version` → `Quark 3.7.0` |
| `./tools/check-flatpak.sh` | vert après épinglage sur `6f7dc22` (manifeste, sources Cargo, metainfo, desktop, icône cohérents ; `desktop-file-validate`, `appstreamcli` et `flatpak-builder-lint` absents localement, vérifiés par le workflow CI `flatpak`) |
| CI GitHub Actions sur `251f8d9` (commit épinglé et tagué) | Rust (msrv, build), flatpak, visual, perf, wiki et pages : tous verts ; le job `build` de Rust a exécuté le vrai gogdl |

## Scénarios de sauvegarde

| Scénario | Couverture | Résultat |
| --- | --- | --- |
| Restauration réussie sans résidu | test unitaire `les_instantanes_sont_listes_et_restaures_avec_sauvegarde_de_securite` | vert |
| Restauration pendant une synchro | test unitaire `une_restauration_attend_la_fin_d_une_synchro` | vert |
| Identifiant d'instantané hostile | test unitaire existant (`../..`, `absent`) | vert |
| Cible GOG sensible | test unitaire `la_cible_gog_refuse_les_dossiers_sensibles` | vert |
| Instantané GOG avant synchro | test Tauri `un_instantane_gog_est_cree_avant_la_synchro` | vert |
| Conflit, envoi, téléchargement, délai, session expirée (vrai gogdl) | `QUARK_TEST_GOGDL=.quark-toolchain/release-v0.1.1/gogdl-quarked-linux-x86_64 cargo test --locked gog_cloud` (SHA-256 vérifié) | 6/6 verts localement et en CI |
| Coupure réseau, arrêt brutal en pleine synchro, suppression locale vs cloud | non simulé de bout en bout ; couvert par les garde-fous de renommage, verrou et instantanés | non exécuté |

## Contrôles manuels restants

**État pour la 3.7.0 : non exécutés.** Ces contrôles demandent de vrais comptes
Epic/GOG, une session graphique réelle, une autre distribution ou une machine
physique ; ils restent ceux de `docs/verification/3.4.2/README.md` et
`docs/verification/3.6.3/README.md`.

1. Comptes Epic et GOG réels : connexion, bibliothèque, installation, lancement,
   déconnexion sans jeton résiduel.
2. Sauvegardes cloud réelles sur deux machines : conflit, instantané, restauration.
3. Succès GOG, temps de jeu boutique GOG, jeu GOG imbriqué.
4. Session graphique X11/Wayland réelle, polices et actions de fenêtre.
5. Distributions CachyOS, Arch, Fedora, SteamOS/Steam Deck : dépendances,
   chemins XDG, Flatpak.
6. Mise à jour intégrée depuis une release 3.6.x réelle vers 3.7.0.
7. Vérification des signatures minisign et des paquets installés sur machine réelle.

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| Workflow `release` sur `v3.7.0` | run `51047472200` vert : jobs `test` et `build` réussis (compilation, AppImage, `.deb`, Flatpak, signatures, publication) |
| Release GitHub `v3.7.0` | publiée le 2026-12-22 à 12:01:55 UTC, non brouillon, non pré-release, 12 assets, https://github.com/Matheotaku4/Quark/releases/tag/v3.7.0 |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign (vérifiées avec `quark::update::verify_signature` et `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.7.0` |
| `.deb` : `Package: quark`, `Version: 3.7.0`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.7.0` |
| AppImage (`APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.7.0` |
| Flatpak | version vérifiée par l'étape `flatpak run io.github.matheotaku4.quark --version` du workflow `release` ; localement : SHA-256 et signature minisign valides, pas de runtime Flatpak installé |
| AUR `quark-bin` | sommes mises à jour depuis l'archive publiée (`e1da6afc10ef9c6c07bfe077906248c02aeb0870b7d750a3f5345b58d622a90a`) ; paquet non publié sur l'AUR |
| CI sur `4a83d23` (commit de mise à jour AUR/vérification) | Rust, flatpak, visual et perf verts au moment du contrôle |

## Suivi sur `main` après l'audit final

L'audit final demandé après la publication a relevé trois écarts corrigés
ensuite sur `main`, sans modification du tag `v3.7.0` ni des artefacts publiés :

- `read_limited` utilise un tampon partagé plafonné à 64 Kio (plus de copies
  accumulées dans un canal non borné), avec test « script trop bavard » existant.
- `gog_pre_snapshot` renvoie une erreur si l'instantané échoue ; les synchros
  manuelle, de fond et avant lancement sont annulées, avec test Tauri
  `un_instantane_gog_impossible_bloque_la_synchro`.
- `sync_prelaunch` n'attend le verrou de sauvegarde qu'une seconde au plus et
  garde le délai total de 45 s, avec test
  `la_synchro_avant_lancement_n_attend_pas_un_verrou_occupe`.

Contrôles après ces correctifs : `cargo fmt --all --check`, clippy cœur et Tauri
avec `-D warnings`, `cargo test --locked` (636 unitaires + 2 `critical_flows` +
6 `gog_cloud_e2e`), `QUARK_TEST_GOGDL=… cargo test --locked gog_cloud` (6/6),
`cargo test --locked --manifest-path quark-tauri/Cargo.toml` (48 unitaires + 1
sécurité), `node --test ui-tests/*.test.mjs` (126/126), `check-version.sh` et
`check-flatpak.sh` : tous verts. Ces correctifs ne sont pas dans les binaires
`v3.7.0` publiés.
