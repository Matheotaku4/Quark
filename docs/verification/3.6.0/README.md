# Vérification de Quark 3.6.0

Date : 2026-12-20. Périmètre : flux bornés, contrôle par site d'extension et
import local, vues enregistrées de la bibliothèque, détection et fusion des
doublons, réduction de l'API publique des mods et préparation de la release.

## Changements couverts

- **Flux plus sûrs.** Budget par recherche : 256 étapes exécutées, 32 requêtes
  HTTP et 64 éléments de `foreach` (`flux trop coûteux` au-delà). Cache mémoire
  borné à 64 entrées de 4 Ko, séparé par extension. Les requêtes exigent une
  réponse non vide (`le site a renvoyé une réponse vide`) et les erreurs
  distinguent délai dépassé, connexion impossible (DNS ou TLS), autre erreur et
  réponse vide. Le code HTTP est mutualisé dans `src/game_search/http.rs`.
- **Extensions.** `disabled_sites` mémorise les sites désactivés sans retirer
  l'extension ; `extensions_refresh` renvoie les états `enabled` corrects.
  `extensions_test_site` interroge le site et affiche la cause d'un échec
  (DNS/TLS, HTTP, délai, réponse vide, aucun résultat donc sélecteur
  possiblement introuvable). `extensions_import_file` importe un manifeste
  local (`file:///chemin`), relu à l'actualisation ; le champ HTTPS refuse
  `file://`.
- **Vues enregistrées.** Le menu Filtres enregistre, applique et supprime des
  vues nommées (`library_views` : recherche, statut, genre, étiquette, favori,
  tri et regroupement).
- **Doublons.** Réglages → Disque détecte les fiches qui partagent un exécutable
  ou un AppID Steam (`duplicate_games`). L'utilisateur choisit la fiche
  conservée ; `merge_games` reprend installations, tags, notes, favoris, temps
  de jeu, sessions et métadonnées sans supprimer de fichiers. Les sessions
  identiques ne sont pas comptées deux fois.
- **Mods.** Seules les fonctions et structures utilisées par Tauri restent
  publiques dans `src/mods/` ; le reste est interne au crate.
- **Documentation et release.** `CHANGELOG.md`, `docs/release-notes.md`, le
  metainfo, les six langues de la fenêtre Nouveautés, `site/index.html`,
  `wiki/Home.md`, `wiki/Library-and-Views.md`, `wiki/Settings.md`,
  `flatpak/README.md` et `docs/extensions/README.md` sont à jour.

## Audit interne

Un audit unique du travail 3.6.0 a été rendu avant le commit de release. Les
corrections retenues et vérifiées sont :

- réponse vide refusée pour une requête `flow` obligatoire, avec test dédié ;
- états `enabled` des sites désactivés conservés par `extensions_refresh`, avec
  test dédié ;
- `file://` refusé par `add_source` (le champ HTTPS) et test dédié ;
- résultat vide du bouton Tester signalé comme sélecteur possiblement
  introuvable ;
- fusion : sélection de la fiche conservée dans l'interface et déduplication
  des sessions identiques, avec test dédié ;
- fixtures des tests d'extension renommées en site générique « Exemple ».

## Résultats locaux

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` et fmt Tauri | OK |
| Clippy cœur et Tauri (`--all-targets --locked -- -D warnings`) | OK |
| `cargo test --locked` | 622 tests unitaires réussis, 5 ignorés ; 2 tests d'intégration (`tests/critical_flows.rs`) réussis |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 45 + 1 réussis |
| `for f in quark-tauri/ui/*.js; do node --check "$f"; done` | OK |
| `node --test ui-tests/*.test.mjs` | 118 verts |
| `tools/check-version.sh` | `Version alignée : 3.6.0` |
| Build Tauri debug | OK ; `--version` = `Quark 3.6.0` |
| `tools/check-flatpak.sh` (manifeste épinglé sur `95bb6fc`) | OK : manifeste, sources Cargo, metainfo, desktop et icône cohérents ; `desktop-file-validate`, `appstreamcli` et `flatpak-builder-lint` absents localement (couverts par la CI flatpak verte) |

Un test `ludusavi::tests::run_backup_reussit_avec_un_code_zero` a échoué une
fois pendant une exécution parallèle, puis est repassé seul et sur la suite
complète (622 + 2 réussis).

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| CI GitHub Actions sur `95bb6fc` | pages et wiki verts ; Rust et flatpak en échec attendu avant l'épinglage du manifeste |
| CI GitHub Actions sur `0a69651` (commit épinglé) | Rust, perf, visual et flatpak verts |
| Workflow `release` sur `v3.6.0` (run `50687300280`) | vert : jobs `test` et `build` réussis |
| Release GitHub `v3.6.0` | publiée le 2026-12-20 à 22:34 UTC, non brouillon, non pré-release, 12 assets |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign (vérifiées avec `quark::update::verify_signature` et `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.6.0` |
| `.deb` : `Package: quark`, `Version: 3.6.0`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.6.0` |
| AppImage (`APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.6.0` |
| Flatpak | somme et signature vérifiées ; le workflow `release` l'installe et contrôle `flatpak run --version` (job vert) ; bundle non installé localement (Flatpak absent) |
| `tools/update-aur-checksums.sh 3.6.0` | sommes AUR mises à jour depuis la release (archive `73b789a9…`, licence `a6efc91b…`) |
| Lancement graphique `--demo` local | non refait : Xvfb absent de la VM de vérification ; le build local et le workflow `release` sont verts |

Le manifeste Flatpak est épinglé sur `95bb6fc7a2ec2f4637ba8f85937cbfe33907fcd9`
(commit de release 3.6.0) et le tag `v3.6.0` pointe sur `0a69651`.

## Suites

- Le budget d'exécution dynamique demandé par l'audit 3.5.0 est en place
  (étapes, requêtes, éléments de `foreach`, cache borné et isolé par extension).
- Les contrôles manuels de comptes et de session graphique réelle restent ceux
  de `docs/verification/3.4.2/README.md`.
