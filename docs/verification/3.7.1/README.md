# Vérification de Quark 3.7.1

Date : 2026-12-22. Périmètre : version corrective et de sécurité (mods,
téléchargements itch.io, délais des processus externes, conflits Epic,
rétention des instantanés, exports Ludusavi, réseau, documentation et
publication). Environnement local : conteneur Linux x86_64, Ubuntu 24.04.5 LTS
(Noble), rustc/cargo 1.100.1, Node.js 24.22.1, sysroot local
`.quark-toolchain`. Aucun test sur une autre distribution, sur SteamOS/Deck
réel, sur X11/Wayland réel ou avec de vrais comptes Epic/GOG/itch.io n'a été
exécuté.

## Audit

Le rapport complet, les corrections et les risques résiduels sont dans
`docs/audit-3.7.1.md`. Un audit indépendant a été relancé après les corrections
et ses constats ont été traités avant le commit de version.

## Changements couverts

- **Mods.** Manifeste avec empreintes et originaux, journal d'installation,
  écritures atomiques, refus des conflits partagés, désinstallation qui ne
  retire que les fichiers inchangés, restauration des originaux, conservation
  des fichiers modifiés (actifs, désactivés ou réactivés) avec copie de
  récupération, quarantaine des anciens manifestes, confirmation dans
  l'interface.
- **itch.io.** Plafond de 20 Gio sur la taille annoncée et les octets reçus,
  comptage sans `Content-Length`, refus des flux tronqués/annulés/trop grands,
  temporaires aléatoires exclusifs, création atomique du dossier et
  préservation d'une installation existante.
- **Processus externes.** Délais Ludusavi (15 min / 60 s), installateur (2 h),
  SteamCMD (30 min) et outils existants ; arrêt du groupe (SIGTERM puis
  SIGKILL), sortie bornée, diagnostics lisibles.
- **Sauvegardes Epic.** Aperçu systématique, empreinte locale, manifeste cloud,
  marqueur `pending`, détection des divergences avec marqueur absent, corrompu
  ou interrompu, résolution explicite, erreurs d'écriture propagées.
- **Instantanés.** Métadonnées et empreinte d'intégrité, rétention configurable
  (nombre et âge), protection des instantanés pré-restauration et importés,
  conservation du dernier vérifié et des contenus altérés ou sans métadonnées,
  purge transactionnelle avec reprise, espace disque affiché, refus de
  restauration d'un instantané altéré, source protégée pendant la restauration.
- **Ludusavi.** Temporaires uniques `0600` créés exclusivement, publication
  sans écrasement, nettoyage après erreur.
- **Réseau.** Résolveur public filtrant les plages locales/privées/réservées
  (IPv4, IPv6, IPv4 mappées, `0.0.0.0/8`), refus des réponses mixtes, contrôle
  des redirections, HTTPS et port zéro refusés.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | vert |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` (cœur) | vert |
| `cargo test --locked` (cœur) | 673 unitaires + 2 `critical_flows` + 6 `gog_cloud_e2e` (sans le binaire réel), 0 échec, 5 ignorés |
| `QUARK_TEST_GOGDL=.quark-toolchain/release-v0.1.1/gogdl-quarked-linux-x86_64 cargo test --locked gog_cloud` | 6/6 verts avec le vrai binaire gogdl |
| `cargo clippy --locked --manifest-path quark-tauri/Cargo.toml --all-targets --all-features -- -D warnings` | vert |
| `cargo test --locked --manifest-path quark-tauri/Cargo.toml` | 48 tests unitaires + 1 test de sécurité, 0 échec |
| `cargo deny check` | vert (advisories, bans, licences, sources) |
| `./tools/check-version.sh` | vert (`Version alignée : 3.7.1`) |
| `node --test ui-tests/*.test.mjs` | 129 réussis, 0 échec |
| `./tools/check-flatpak.sh` | à compléter après épinglage du manifeste |
| Build de production Tauri | à compléter |
| CI GitHub Actions sur le commit épinglé et tagué | à compléter après publication |
| Release GitHub `v3.7.1` et artefacts | à compléter après publication |
| AUR `quark-bin` | sommes à mettre à jour après publication de l'archive |

## Scénarios de résistance couverts par les tests

| Scénario | Couverture | Résultat |
| --- | --- | --- |
| Installation puis désinstallation normale | test `installation_puis_desinstallation_normale_supprime_le_fichier_cree` | vert |
| Installation sur fichier existant, restauration de l'original | test `installation_sur_un_fichier_existant_puis_desinstallation_restaure_l_original` | vert |
| Modification manuelle puis désinstallation | test `un_fichier_modifie_manuellement_est_preserve_a_la_desinstallation` | vert |
| Modification manuelle puis mise à jour ou réactivation | tests `une_mise_a_jour_qui_remplace_un_fichier_modifie_est_refusee_sans_ecraser`, `une_reactivation_qui_ecraserait_un_fichier_modifie_est_refusee` | vert |
| Fichier désactivé modifié | test `un_fichier_desactive_modifie_est_conserve_a_la_desinstallation` | vert |
| Fichier supprimé à la main, mise à jour, deux mods partagés | tests dédiés dans `src/mods/tests.rs` | vert |
| Arrêt brutal pendant installation ou désinstallation | tests `arret_brutal_pendant_une_installation_est_annule_au_redemarrage`, `arret_brutal_pendant_une_desinstallation_est_annule_au_redemarrage` | vert |
| Lien symbolique (fichier et dossier parent), chemin Unicode, traversée | tests dédiés dans `src/mods/tests.rs` | vert |
| Téléchargement trop grand, tronqué, annulé, temporaires concurrents | tests dans `src/providers/itch.rs` | vert |
| Processus bloquant, sortie bornée, délai Ludusavi | tests `une_commande_bloquee_est_arretee_et_sa_sortie_reste_bornee`, `une_commande_ludusavi_bloquee_est_arretee_au_delai` | vert |
| Exports Ludusavi concurrents, permissions, erreur nettoyée | tests dans `src/ludusavi.rs` | vert |
| Conflits Epic, marqueur absent/corrompu/interrompu, empreinte | tests dans `src/providers/cloud_saves.rs` | vert |
| Rétention, instantané altéré, plan corrompu, purge interrompue, restauration ancienne | tests dans `src/providers/cloud_saves.rs` | vert |
| DNS rebinding, adresses malformées, redirections, plages privées | tests dans `src/net.rs` | vert |
| Réseau coupé, disque plein, permissions refusées réelles | non simulé de bout en bout ; couvert par les garde-fous d'erreur et de rollback | non exécuté |

## Contrôles manuels restants

**État pour la 3.7.1 : non exécutés.** Ces contrôles demandent de vrais
comptes, une session graphique réelle, une autre distribution ou une machine
physique.

1. Comptes Epic et GOG réels : connexion, bibliothèque, installation, lancement,
   déconnexion sans jeton résiduel.
2. Sauvegardes cloud réelles sur deux machines : conflit, instantané,
   restauration.
3. Compte itch.io réel et téléchargement d'un gros jeu.
4. Session graphique X11/Wayland réelle, polices et actions de fenêtre.
5. Distributions CachyOS, Arch, Fedora, SteamOS/Steam Deck : dépendances,
   chemins XDG, Flatpak.
6. Mise à jour intégrée depuis une release 3.7.0 réelle vers 3.7.1.
7. Vérification des signatures minisign et des paquets installés sur machine
   réelle.

## Contrôles après publication

À compléter après le commit, le tag, la CI, le build de production et la
release `v3.7.1`.
