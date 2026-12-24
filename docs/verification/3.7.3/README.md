# Vérification de Quark 3.7.3

Date : 2026-12-24. Périmètre : version de maintenance (fiabilité des
sauvegardes, archives, mises à jour, configuration et sessions ; sécurité des
entrées ; cache et décodage bornés ; contrôles de maintenance partagés).
Environnement local : conteneur Linux x86_64, Ubuntu 24.04.5 LTS (Noble),
rustc/cargo stable 1.100.1, Rust 1.89.0 et 1.90.0 pour la MSRV, Node.js
24.22.1, sysroot local `.quark-toolchain`. Aucun test sur une autre
distribution, sur SteamOS/Deck réel, sur X11/Wayland réel ni avec un vrai jeu
n'a été exécuté.

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté après les
changements initiaux. Ses constats utiles ont été corrigés et revérifiés
localement avant les commits de version, sans second audit : migration
héritée bloquée sans écriture ni déplacement de secrets, publication des
instantanés par préparation puis renommage atomique, refus des instantanés non
vérifiés, bornage des images distantes, préservation des sessions encore
vivantes, identité des groupes de processus et mise à jour des preuves.
Au moment de l'audit et des contrôles locaux, aucune publication, aucun push et aucun tag n'avaient été effectués ; la publication a été faite ensuite, sur demande explicite du mainteneur.

## Changements couverts

### P0 — Données et sauvegardes

- **Sauvegardes cloud (`src/providers/cloud_saves.rs`).** Verrous par ressource
  pour sérialiser synchronisation et restauration ; erreurs des fournisseurs
  propagées et affichées sans vider le cache local ; instantanés préparés dans
  un dossier de préparation ignoré par le listing, leur empreinte et leurs
  métadonnées durables sont écrites, puis le dossier est renommé atomiquement
  vers son identifiant définitif ; les restes d'une création interrompue sont
  nettoyés au listing ou à la création suivante ; une restauration refuse tout
  instantané non vérifié ou altéré et vérifie à nouveau la copie préparée
  avant de toucher à la cible ; marqueurs de purge et de restauration
  interrompus repris ou annulés sans suppression hasardeuse ; empreinte
  publique `snapshot_digest_of` pour les mesures.
- **Extraction (`src/unpack.rs`).** Staging, validation des chemins et tailles,
  refus des traversées et des écritures hors destination, conservation des
  liens symboliques Proton, publication atomique, rollback, annulation
  coopérative et nettoyage après archive corrompue.
- **Configuration (`src/config/library.rs`, `src/config/tests.rs`).** Limite
  `MAX_CONFIG_BYTES = 64 Mio` en lecture et écriture ; copie de secours unique
  et privée (`0600`) vérifiée octet par octet avant migration ; migration
  annulée si la sauvegarde échoue, y compris les migrations d'onglet, de
  secrets et la réécriture des champs hérités ; une sauvegarde ultérieure d'un
  ancien schéma refait d'abord une copie vérifiée ; écriture atomique avec
  `fsync` du fichier et du dossier ; configuration tronquée ou illisible
  conservée en copie et passage en lecture seule avec erreur claire ; champs
  inconnus préservés ; secrets absents des messages d'erreur.

### P1 — Processus, sessions, mises à jour, fournisseurs et sécurité

- **Processus et sessions (`src/process.rs`, `src/session.rs`,
  `quark-tauri/src/launch.rs`, `quark-tauri/src/main.rs`).** Identité des
  processus par PID et heure de démarrage `/proc`, marqueurs et battement de
  cœur, récupération des sessions interrompues sans double comptage ; une
  session encore vivante garde son marqueur et n'est jamais créditée ni
  supprimée par un autre démarrage ; un groupe dont le chef a une autre heure
  de démarrage est reconnu comme PID réutilisé ; réservation du lancement
  Steam.
- **Mises à jour (`src/update.rs`).** Téléchargement dans des fichiers
  temporaires exclusifs (`create_new`, `0600`) aux noms uniques ; signature,
  somme, archive et version validées avant publication ; nettoyage de
  l'archive, de la signature et des temporaires ; sauvegarde unique ; rollback
  de l'ancien binaire même quand une erreur secondaire survient.
- **Fournisseurs et interface (`quark-tauri/src/providers/*`,
  `quark-tauri/ui/providers.js`).** Une erreur réseau ou une réponse vide
  conserve la bibliothèque en cache, produit un avertissement structuré et
  distingue un succès partiel Epic ; les installations Epic ne sont pas
  perdues par un repli.
- **Sécurité.** Décodeur d'images partagé et borné (`artwork::decode_bounded` :
  8192 px de côté, 64 Mio alloués, 64 Mio de fichier) utilisé pour les
  jaquettes, réalisations et imports ; toute image distante est décodée avec
  ces limites avant d'être enregistrée et `fits` refuse les dimensions
  supérieures à 8192 px ; le protocole d'assets Tauri est plafonné à 64 Mio et
  refuse les dossiers ; construction du client HTTP en `Result` ;
  suppression des `unwrap()`/`expect()` dangereux de production ; tests avec
  valeurs factices de secrets, permissions refusées, fichier source absent,
  réponses réseau lentes, coupées, tronquées, trop volumineuses et invalides.
- **Extensions et thèmes.** Les extensions restent déclaratives (sites,
  fournisseurs et thèmes validés par schéma) : aucun code, script ou HTML
  arbitraire n'est exécuté. Les thèmes d'extension ne contiennent que des
  couleurs hexadécimales validées (`#RGB` ou `#RRGGBB`), appliquées comme
  variables CSS par `applySettings`, et leurs noms sont échappés avant
  affichage.

### P2 — Efficacité, mémoire, architecture et CI

- **Cache de l'interface (`quark-tauri/ui/cache.js`, `core.js`, `library.js`,
  `app.js`).** `QuarkCache` limite chaque cache nommé à 32 entrées, TTL de
  10 minutes, éviction LRU et invalidation existante aux changements de
  bibliothèque ; le
  rafraîchissement périodique de 15 s ne redessine que si la signature des
  jeux en cours change. Tests `ui-tests/cache.test.mjs` : 3 réussis.
- **Benchmark (`examples/bench_quark.rs`).** Mesure reproductible avec les
  crates existantes, sans seuils machine. Commande :
  `cargo run --release --locked --example bench_quark` (2000 jeux, 5 itérations
  par défaut, `QUARK_BENCH_ITERATIONS` pour changer).
- **MSRV.** Le cœur déclare `rust-version = "1.89"` et passe
  `cargo +1.89.0 check --locked`. Les dépendances Tauri 2.12 verrouillées
  exigent rustc 1.90 (`tauri`, `muda`, `tauri-build`, `tauri-utils`…) : la
  version minimale déclarée pour `quark-tauri` est donc `1.90`, vérifiée par
  `cargo +1.90.0 check --locked --manifest-path quark-tauri/Cargo.toml`. La CI
  teste les deux versions dans deux tâches distinctes.
- **Contrôles partagés.** `tools/ci-rust-checks.sh` centralise formatage,
  Clippy (cœur avec `--all-features`, Tauri), tests Rust des deux crates et
  contrôles JavaScript. `rust.yml` et `release.yml` l'appellent tous les deux ;
  `rust.yml` garde en plus la version, la recette Flatpak, le test GOG avec le
  vrai gogdl et `cargo deny`.

## Décision d'architecture

Les gros modules n'ont pas été découpés dans cette version de maintenance.
Tailles mesurées (production + tests intégrés) :

| Fichier | Lignes | Part principale |
| --- | ---: | --- |
| `src/providers/cloud_saves.rs` | 3337 | 2049 production, 1288 tests |
| `src/providers/gog.rs` | 2928 | 1716 production, 1212 tests |
| `quark-tauri/src/main.rs` | 1872 | 488 production, 1384 tests et commandes CLI testées |
| `src/providers/gog_library.rs` | 1814 | 1333 production, 481 tests |
| `src/session.rs` | 1718 | 1091 production, 627 tests |
| `src/unpack.rs` | 1417 | 670 production, 747 tests |
| `src/update.rs` | 1510 | 887 production, 623 tests |

Le découpage de `cloud_saves.rs`, `gog.rs`, `main.rs` ou `gog_library.rs`
toucherait des frontières de responsabilités et des tests nombreux sans
corriger de défaut identifié ; le risque de régression dépasse le bénéfice
pour une version de maintenance. Les nouveaux helpers sont placés dans les
modules existants pour limiter les changements. Un découpage pourra être fait
dans une version dédiée, avec les tests déplacés dans le même changement.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` | verts |
| `cargo clippy --all-targets --all-features --locked -- -D warnings` (cœur) | vert |
| `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` | vert |
| `cargo test --locked` (cœur) | 736 unitaires + 2 `critical_flows` + 6 `gog_cloud_e2e` (sans le binaire réel) + 0 doc-test, 0 échec, 5 ignorés |
| `QUARK_TEST_GOGDL=.quark-toolchain/release-v0.1.1/gogdl-quarked-linux-x86_64 cargo test --locked gog_cloud` | 6/6 verts avec le vrai binaire gogdl |
| `cargo test --locked --manifest-path quark-tauri/Cargo.toml` | 57 unitaires + 1 test de sécurité, 0 échec |
| `node --test ui-tests/*.test.mjs` | 143 réussis, 0 échec |
| `for f in quark-tauri/ui/*.js; do node --check "$f"; done` | vert |
| `cargo +1.89.0 check --locked` | vert (cœur, cible temporaire séparée) |
| `cargo +1.90.0 check --locked --manifest-path quark-tauri/Cargo.toml` | vert (Tauri, cible temporaire séparée) |
| `cargo deny check` | vert (advisories, bans, licenses, sources) |
| `./tools/check-version.sh` | vert (`Version alignée : 3.7.3`) |
| `./tools/check-flatpak.sh` | vert après épinglage du manifeste sur le commit de préparation ; `desktop-file-validate`, `appstreamcli` et `flatpak-builder-lint` absents localement |
| Build de production Tauri (`cargo build --release --locked --manifest-path quark-tauri/Cargo.toml`) | vert en 3 min 00 s après les corrections d'audit ; binaire `--version` → `Quark 3.7.3` |
| CI GitHub Actions sur `5859315` (commit tagué) | Rust, flatpak, visual, perf, wiki et pages verts (runs `51569392434`, `51569392442`, `51569392493`, `51569392466`, `51569392680`, `51569392498`) |
| Release GitHub sur `v3.7.3` | run `51571042221` vert : jobs `test` et `build` réussis (compilation, AppImage, `.deb`, Flatpak, signatures, publication) |

## Mesures de référence (avant/après)

Mesures uniques sur la bibliothèque synthétique du benchmark (2000 jeux,
5 itérations, configuration de 6,38 Mio, profil release), avant les derniers
ajouts de tests et sans comparaison de performance :

| Opération | Médiane |
| --- | ---: |
| Chargement de la bibliothèque | 18,31 ms |
| Recherche | 209,5 ms |
| Tri et filtrage | 6,08 ms |
| Sérialisation | 20,87 ms |
| Persistance | 21,94 ms |
| Création d'instantané (300 fichiers, 600 Kio) | 51,11 ms |
| Validation d'instantanés | 14,30 ms |
| Empreinte de sauvegarde | 1,27 ms |
| Extraction tar.gz | 12,30 ms |
| Lecture de fichiers de succès locaux | 1,16 ms |

Aucun gain de vitesse n'est revendiqué : seule la référence reproductible est
fournie.

## Risques restants et limites

- **Outils Flatpak absents localement** : `desktop-file-validate`,
  `appstreamcli`, `flatpak-builder-lint` et la construction Flatpak complète
  sont réalisés par le workflow CI `flatpak`, vert sur `5859315` (run `51569392442`).
- **Réseau et services réels** : les tests réseau utilisent un serveur HTTP
  local et des réponses simulées ; aucun compte Epic, GOG ou itch.io réel n'a
  été utilisé. Le test GOG utilise le vrai binaire gogdl avec un faux serveur
  local.
- **Systèmes** : pas de test sur SteamOS/Deck, Wayland/X11 réel, autre
  distribution ou vrai jeu ; les chemins `/proc` propres à Linux sont testés
  sur ce conteneur.
- **AUR** : `packaging/aur/quark-bin/PKGBUILD` et `.SRCINFO` portent la version
  3.7.3 et les sommes de l'archive publiée
  (`9cc4a287be42c486433b071e6e9a56f2e8b9c7e97a3212dc4e5b9ae6a2e2552a`) et de
  `LICENSE`, mises à jour par `tools/update-aur-checksums.sh 3.7.3` (le paquet
  n'est pas encore publié sur l'AUR).
- **Audit** : un seul audit indépendant a été fait pour ce message ; il ne
  remplace pas un audit de sécurité externe.
- **Fusion Epic** : `sync_epic_result` puis `merge_provider_sync` appliquent
  encore deux fusions successives avec la liste d'installations vérifiées vide
  au second passage. Le comportement est couvert par les tests de conservation
  des installations et des opérations en cours, mais la double passe reste un
  point de maintenance à simplifier dans une version ultérieure.
- **Restauration** : l'interface désactive le bouton **Restaurer** pour un
  instantané non vérifié ; le backend refuse aussi la restauration.

## Checklist

| Élément | Statut | Preuve |
| --- | --- | --- |
| Sauvegardes cloud verrouillées, erreurs et instantanés atomiques | RÉSOLU | `src/providers/cloud_saves.rs`, 41 tests cloud dont préparation/nettoyage et refus non vérifié |
| Extraction d'archives en staging, rollback, annulation, liens sûrs | RÉSOLU | `src/unpack.rs`, tests corrompue/annulation/liens |
| Mises à jour : temporaires exclusifs, validation complète, rollback, nettoyage | RÉSOLU | `src/update.rs`, 22 tests `update::` |
| Configuration : limite 64 Mio, sauvegarde vérifiée, migration atomique, erreurs sans secrets | RÉSOLU | `src/config/library.rs`, 92 tests `config::` dont migration héritée bloquée |
| Sessions : identité PID, marqueurs, récupération, Steam | RÉSOLU | `src/process.rs`, `src/session.rs`, tests session vivante et PID réutilisé |
| Fournisseurs : cache conservé, avertissements structurés, succès partiel | RÉSOLU | `quark-tauri/src/providers/sync.rs`, tests dédiés |
| Images et assets bornés (imports, images distantes, assets Tauri) | RÉSOLU | `artwork::decode_bounded`, `fits`, `quark-tauri/src/window.rs`, tests limite |
| Client HTTP sans panique, unwraps dangereux supprimés | RÉSOLU | `src/net.rs`, `src/artwork.rs`, appelants, Clippy strict |
| Tests réseau locaux, permissions, fichiers absents, secrets factices | RÉSOLU | `src/net.rs` (2 nouveaux tests), `src/config/tests.rs`, `src/artwork.rs` |
| Extensions/thèmes sans code ni HTML arbitraire | RÉSOLU | validation `extensions.rs`, couleurs hexadécimales, noms échappés |
| Cache interface borné (32 entrées par cache nommé)/TTL/LRU et rafraîchissement conditionnel | RÉSOLU | `quark-tauri/ui/cache.js`, `ui-tests/cache.test.mjs` |
| Benchmark reproductible et baseline | RÉSOLU | `examples/bench_quark.rs`, tableau ci-dessus |
| Architecture des gros modules examinée | RÉSOLU | décision et tailles ci-dessus |
| MSRV cœur 1.89 et Tauri 1.90 déclarées et vérifiées | RÉSOLU | `Cargo.toml`, `quark-tauri/Cargo.toml`, contrôles `cargo +1.89.0`/`+1.90.0`, CI |
| Contrôles CI communs sans divergence | RÉSOLU | `tools/ci-rust-checks.sh`, `rust.yml`, `release.yml` |
| Version 3.7.3 alignée, changelog, notes, README, wiki, site, metainfo, i18n | RÉSOLU | `tools/check-version.sh`, `git diff` |
| Manifeste Flatpak épinglé et sources Cargo cohérentes | RÉSOLU | `./tools/check-flatpak.sh` après commit de préparation |
| Tests complets cœur, Tauri, UI, deny, fmt, clippy | RÉSOLU | tableau des contrôles locaux |
| Test instable du cache global des flux neutralisé par un verrou de test | RÉSOLU | `lock_flow_cache` dans `src/game_search/flow.rs`, 5 exécutions parallèles de `game_search::` vertes |
| Audit indépendant unique et corrections | RÉSOLU | rapport d'audit de ce message, corrections revérifiées |
| Outils Flatpak locaux (`desktop-file-validate`, `appstreamcli`, `flatpak-builder-lint`) | BLOQUÉ | absents du conteneur ; exécutés par le workflow CI `flatpak` |
| Test sur SteamOS/Deck, Wayland/X11 réel, vrai jeu, autre distribution | À FAIRE | hors périmètre du conteneur, à faire avant annonce si nécessaire |
| Push de `main`, tag `v3.7.3`, release GitHub | RÉSOLU | `main` poussé jusqu'à `5859315` ; CI verte ; tag `v3.7.3` poussé ; release publiée le 2026-12-24 à 11:22:48 UTC avec 12 assets |
| Publication du paquet sur l'AUR | À FAIRE | `quark-bin` n'est pas encore publié sur l'AUR ; `PKGBUILD` et `.SRCINFO` prêts dans `packaging/aur/quark-bin/` |
| Sommes AUR de l'archive 3.7.3 | RÉSOLU | `tools/update-aur-checksums.sh 3.7.3` ; archive `9cc4a287be42c486433b071e6e9a56f2e8b9c7e97a3212dc4e5b9ae6a2e2552a`, `LICENSE` `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b` ; `tools/check-version.sh` vert |

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| Workflow `release` sur `v3.7.3` | run `51571042221` vert du 2026-12-24 11:01:20 au 11:22:57 UTC : jobs `test` et `build` réussis (compilation, AppImage, `.deb`, Flatpak, signatures, publication), https://github.com/Matheotaku4/Quark/actions/runs/51571042221 |
| Release GitHub `v3.7.3` | publiée le 2026-12-24 à 11:22:48 UTC, non brouillon, non pré-release, 12 assets, https://github.com/Matheotaku4/Quark/releases/tag/v3.7.3 |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign (vérifiées avec `minisign-verify` 0.3.0, même vérification que `quark::update::verify_signature`, et `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.7.3` (avec le sysroot local `.quark-toolchain`) |
| `.deb` : `Package: quark`, `Version: 3.7.3`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.7.3` |
| AppImage (`APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.7.3` |
| Flatpak | version vérifiée par l'étape `flatpak run io.github.matheotaku4.quark --version` du workflow `release` (`Quark 3.7.3`) ; localement : SHA-256 et signature minisign valides, pas de runtime Flatpak installé |
| AUR `quark-bin` | `pkgver=3.7.3`, sommes de l'archive publiée (`9cc4a287be42c486433b071e6e9a56f2e8b9c7e97a3212dc4e5b9ae6a2e2552a`) et de `LICENSE` mises à jour par `tools/update-aur-checksums.sh 3.7.3` ; `tools/check-version.sh` vert ; paquet non publié sur l'AUR |

La publication du paquet sur l'AUR reste à faire par le mainteneur : voir
`packaging/aur/quark-bin/README.md`.
