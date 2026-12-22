# Audit de stabilisation Quark 3.7.0

Date : 2026-12-22. Base auditée : Quark 3.6.3 (`ec19f77`). Cet audit couvre le
cœur Rust, l'intégration Tauri, les sauvegardes locales et cloud, les
téléchargements et installations, les mods, les extensions, les migrations,
les profils, les permissions et les workflows. Les corrections sont listées
avec leur état : **corrigé** (avec test de régression) ou **reporté** (risque
résiduel documenté).

## Risques CRITICAL

Aucun probleme CRITICAL n'a ete identifie : aucune perte de donnees
silencieuse systematique, aucune execution de code arbitraire ni aucun
contournement de signature n'a ete trouve.

## Risques HIGH

| # | Probleme | Fichiers | Correction |
| --- | --- | --- | --- |
| H1 | Restauration d'instantané non atomique : le dossier cible est vidé fichier par fichier avant la copie, sans remise en état en cas d'échec ou d'arrêt brutal. | `src/providers/cloud_saves.rs` | **corrigé** : échange par renommage du dossier cible et du dossier préparé, remise en état si le second renommage échoue ; test de restauration sans résidu et refus d'identifiant hostile. |
| H2 | Aucun verrou autour des synchros et restaurations : deux synchros du même jeu ou une restauration pendant une synchro peuvent écrire le même dossier. | `src/providers/cloud_saves.rs` | **corrigé** : verrou d'opération commun à `sync_with` et `restore_snapshot`, test de blocage. |
| H3 | GOG : le téléchargement automatique remplace les sauvegardes locales sans instantané préalable (contrairement à Epic). | `quark-tauri/src/extras/cloud.rs`, `src/providers/cloud_saves.rs` | **corrigé** : instantané local avant toute synchro GOG pouvant télécharger (manuelle, de fond, après installation, avant lancement) ; un échec d'instantané annule désormais la synchro (correctif post-publication sur `main`). |
| H4 | Chemin de sauvegarde GOG non validé avant écriture : un chemin relatif, `/` ou le dossier personnel peut être transmis à `gogdl`. | `src/providers/cloud_saves.rs` | **corrigé** : chemin absolu, canonique et hors cibles sensibles, test de refus. |
| H5 | `recover_interrupted_installs` n'est jamais appelé : après un crash, un jeu reste « Installation… » pour toujours. | `src/providers/operations.rs`, `quark-tauri/src/main.rs` | **corrigé** : récupération au démarrage de l'application (avant création de l'état Tauri) et sauvegarde si l'état change ; tests existants de récupération d'un dossier incomplet et d'un dossier complet conservés. |
| H6 | Les clés API stockées peuvent disparaître si `credentials.json` ne peut pas être écrit : les champs en mémoire sont vidés et les erreurs d'écriture sont ignorées. | `src/config/library.rs` | **corrigé** : `save()` propage l'erreur des identifiants ; une migration n'efface une clé qu'après écriture réussie ; test d'un fichier illisible/corrompu et de conservation des secrets en mémoire. |
| H7 | Validation d'URL publique purement syntaxique : `localhost.`, noms à un seul label (`nas`), `.local`/`.lan`, plages multicast/réservées, et URL de couverture de fournisseur non validées. | `src/net.rs`, `src/metadata.rs` | **corrigé** : normalisation du point final, refus des noms locaux et à label unique, plages IPv4/IPv6 non publiques, validation des couvertures. La résolution DNS n'est pas épinglée : le rebinding DNS reste un risque résiduel documenté. |
| H8 | PID de jeu enveloppé Ludusavi obsolète : `game.pid` n'est pas supprimé avant relance, les signaux peuvent viser un ancien groupe. | `src/session.rs` | **corrigé** : suppression du fichier PID avant lancement, test de suppression d'un PID obsolète. |
| H9 | Script avant lancement et installateur bloqués par un descendant qui garde stdout/stderr ouvert après la sortie du chef. | `src/session.rs`, `src/providers/runner.rs` | **corrigé** : drainage borné des tubes, arrêt du groupe résiduel pour les scripts et le runner fournisseur, attente limitée à 300 ms pour l'installateur (qui détache ses lecteurs sans tuer le groupe), tests de descendant bloquant. |

## Risques MEDIUM

| # | Probleme | Fichiers | Correction |
| --- | --- | --- | --- |
| M1 | Migration `save_root` non idempotente : `save_backup_dir` n'est jamais effacé, un dossier de sauvegarde vidé revient. | `src/config/settings.rs` | **corrigé** : champ hérité vidé après reprise, test d'idempotence. |
| M2 | Sauvegarde avant migration d'héritage : échec de copie ignoré, nom de sauvegarde non unique, droits non restreints. | `src/config/library.rs` | **corrigé** : nom unique, mode 0600, migration non validée si la copie échoue. |
| M3 | Profil : somme des sessions sujette à débordement, lecture sans plafond réel après vérification de taille, export non atomique. | `src/profile.rs` | **corrigé** : additions saturantes, lecture bornée de fichier régulier, écriture atomique (profil et paquet), tests. |
| M4 | Profil : variables d'environnement sensibles exportées malgré la promesse « aucun secret ». | `src/profile.rs` | **corrigé** : filtrage des noms contenant TOKEN/SECRET/PASSWORD/API_KEY/AUTH/CREDENTIAL, test. |
| M5 | Mise à jour : hôte autorisé vérifié sans schéma HTTPS, identifiants ni port ; rollback supprime la cible avant de renommer. | `src/update.rs` | **corrigé** : schéma HTTPS, absence d'identifiants, port 443 par défaut, renommage direct, tests. |
| M6 | `verify_binary_version` sans délai maximal : un binaire cassé bloque la mise à jour. | `src/update.rs` | **corrigé** : délai borné et arrêt du processus, test. |
| M7 | Registre Epic : un fichier corrompu est remplacé par `{games:{}}` puis réécrit avec une seule entrée ; fichier temporaire fixe sans `fsync`. | `src/providers/epic_bridge.rs` | **corrigé** : fichier corrompu refusé, écriture sérialisée avec temporaire unique et `sync_all`, tests. |
| M8 | Manifeste `goggame-<id>.info` écrit sans atomicité : un arrêt laisse un JSON tronqué. | `src/providers/gog.rs` | **corrigé** : écriture temporaire + renommage, test. |
| M9 | Cache des extensions : fichier temporaire `.tmp-<pid>` non unique. | `src/extensions.rs` | **corrigé** : identifiant unique, test. |
| M10 | Mods : écrasement de fichiers non gérés et suppression de fichiers modifiés par l'utilisateur à la désinstallation ; opérations non sérialisées. | `src/mods/install.rs`, `src/mods/downloads.rs` | **reporté** : nécessite une sauvegarde/restauration des fichiers préexistants et une refonte du manifeste des mods ; documenté comme risque résiduel. |
| M11 | Téléchargements itch.io : fichier `.part` laissé en cas d'erreur, pas de plafond de taille ; archive de mod jusqu'à 32 Gio après 512 Mo téléchargés. | `src/providers/itch.rs`, `src/mods/downloads.rs`, `src/unpack.rs` | **reporté** : plafonds et reprise à définir par fournisseur ; documenté. |
| M12 | Ludusavi et `wineboot` MSI sans délai maximal. | `src/ludusavi.rs`, `src/installer.rs` | **reporté** : un arrêt par délai doit être validé sur un vrai backend Ludusavi/Proton ; documenté. |
| M13 | Détection de conflit Epic désactivée si le marqueur est absent/corrompu, tolérance de 2 s. | `src/providers/cloud_saves.rs` | **reporté** : changer ce comportement modifie la résolution automatique Epic ; à traiter avec un format de marqueur versionné. |
| M14 | Profil : `patch_game_raw` accepte un changement d'`id` fourni par le rendu. | `quark-tauri/src/features/settings.rs` | **corrigé** : identifiant refusé s'il diffère de la cible, test. |

## Risques LOW et défense en profondeur

| # | Probleme | Fichiers | Correction |
| --- | --- | --- | --- |
| L1 | Export Ludusavi : nom temporaire non unique, écrasement implicite. | `src/ludusavi.rs` | **reporté** (comportement d'export inchangé pour ne pas casser les flux existants). |
| L2 | Instantanés `save-conflicts` sans rétention ; la création d'un instantané à chaque synchro GOG (manuelle, de fond, après installation, avant lancement) augmente la fréquence et l'espace utilisé. | `src/providers/cloud_saves.rs` | **reporté** : purge à ajouter avec réglage utilisateur. |
| L3 | `open_url` lance `xdg-open` sans récolter l'enfant. | `quark-tauri/src/features/updates.rs` | **corrigé** : récolte de l'enfant. |
| L4 | CSP sans `base-uri`, `object-src` ni `frame-src` explicites. | `quark-tauri/tauri.conf.json` | **corrigé** : directives `'none'` ajoutées, test de sécurité. |

## Correctifs postérieurs au tag `v3.7.0` (branche `main`)

L'audit final après publication a relevé trois écarts, corrigés sur `main`
mais absents des artefacts publiés `v3.7.0` :

- `read_limited` n'accumule plus de copies de 64 Kio par lecture : le tampon
  est partagé et plafonné, avec un simple signal de fin.
- Un instantané GOG impossible annule la synchro au lieu d'être ignoré.
- La synchro avant lancement n'attend le verrou de sauvegarde qu'une seconde
  au plus et son délai total reste de 45 s.

## Vérifications effectuées

Environnement : Ubuntu 24.04.5 LTS x86_64 (conteneur), rustc/cargo 1.100.1,
Node.js 24.22.1, sysroot local `.quark-toolchain`. Aucune autre distribution,
aucun SteamOS/Deck réel, aucune session X11/Wayland réelle et aucun compte
Epic/GOG réel n'ont été testés ; ces contrôles restent manuels et sont listés
dans `docs/verification/3.7.0/README.md`.

- `cargo fmt --all --check` et `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` : verts.
- `cargo clippy --all-targets --locked -- -D warnings` (cœur et Tauri) : verts.
- `cargo test --locked` : 635 unitaires, 2 `critical_flows`, 6 `gog_cloud_e2e` (0 échec, 5 ignorés).
- `QUARK_TEST_GOGDL=… cargo test --locked gog_cloud` avec le vrai gogdl-quarked 0.1.1 : 6/6 verts.
- `cargo test --locked --manifest-path quark-tauri/Cargo.toml` : 47 unitaires + 1 sécurité, 0 échec.
- `cargo deny check` : vert.
- `node --check quark-tauri/ui/*.js` : vert ; `node --test ui-tests/*.test.mjs` : 126/126 verts.
- `./tools/check-version.sh` : vert (`Version alignée : 3.7.0`).
- Build de production Tauri, `./tools/check-flatpak.sh` après épinglage, CI GitHub Actions et artefacts de la release 3.7.0 : voir `docs/verification/3.7.0/README.md`.
