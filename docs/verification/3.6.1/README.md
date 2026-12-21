# Vérification de Quark 3.6.1

Date : 2026-12-21. Périmètre : retrait des vues enregistrées, alignement du
bouton Filtres, déplacement du bouton d'ajout dans la barre du bas, mise à jour
de la documentation et préparation de la release.

## Changements couverts

- **Vues enregistrées retirées.** Le sélecteur de vues, l'enregistrement et la
  suppression d'une vue sortent de l'interface ; le menu Filtres ne garde que
  statut, genre, étiquette et favori. `SavedView`, `library_views` et sa valeur
  par défaut quittent `src/config/settings.rs`, les clés `views.*` quittent les
  traductions et le CSS ne contient plus `.viewbox`. Un test Rust vérifie
  qu'une configuration 3.6.0 qui contient encore `library_views` se charge
  toujours.
- **Bouton Filtres aligné.** `.fl.menu{margin-top:0}` annule la marge héritée
  de `.fl` ; en mode Deck, `.fl>.tb` fait 44 × 44 px comme le champ de
  recherche. Sur la capture `library.png`, le centre de l'icône Filtres et
  celui du champ de recherche sont au même axe (118,5 px).
- **Bouton + déplacé.** Le bouton d'ajout quitte la barre du haut
  (`renderTop`). La barre du bas de la bibliothèque contient désormais, dans
  l'ordre, le tri `#sort`, le bouton statique `#add-game` (SVG +, libellé et
  titre `Ajouter un jeu` posés par `applySettings`) et le regroupement
  `#group`. Les options de regroupement affichent la valeur d'abord
  (`Statut · Grouper`) avec une largeur et une taille adaptées pour que les
  deux libellés restent lisibles. La vue grille, sans barre latérale, n'affiche
  pas ce bouton ; l'ajout y reste accessible par Ctrl+K et le dialogue
  d'ajout.
- **Documentation et traductions.** `CHANGELOG.md`, `docs/release-notes.md`,
  le metainfo, les six langues de la fenêtre Nouveautés, `README.md`,
  `wiki/Home.md`, `wiki/Library-and-Views.md`, `wiki/Getting-Started.md`,
  `wiki/Settings.md`, `site/index.html`, `flatpak/README.md` et le paquet AUR
  sont à jour.
- **Captures de référence.** Les 11 captures `ui-tests/reference/ui/*.png` sont
  régénérées localement via Xvfb. Les écrans inchangés ont été comparés aux
  anciennes références avec 0 bloc au-delà de la tolérance ; la CI `visual` est
  verte sur le commit épinglé.

## Audit interne

Un audit unique du travail 3.6.1 a été rendu avant le commit de release. Les
corrections retenues et vérifiées sont :

- libellé du regroupement tronqué (`Grouper ·`) : valeur affichée d'abord,
  largeur de barre et taille de police ajustées, capture `library.png`
  régénérée et contrôlée (`Statut · Grouper` lisible) ;
- bouton + à propriétaire unique : balisage statique dans `index.html`, SVG
  inclus, libellé et titre gérés par `applySettings` dans `core.js` ;
- commentaire obsolète de `i18n-extra.js` supprimé ;
- tests 3.6 dédupliqués : `version-3-6.test.mjs` ne garde que les fonctions
  3.6 et `disabled_sites`, le nouveau `version-3-6-1.test.mjs` couvre le
  retrait des vues, l'ordre de la barre du bas, l'alignement et les
  traductions 3.6.1 ;
- formulation du README sur les contrôles de la bibliothèque reprise.

L'audit a aussi contrôlé en `--demo` un clic réel sur + (ouvre le dialogue
d'ajout) et sur Filtres (ouvre le panneau), et mesuré l'alignement de l'icône.

## Résultats locaux

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` et fmt Tauri | OK |
| Clippy cœur et Tauri (`--all-targets --locked -- -D warnings`) | OK |
| `cargo test --locked` | 622 tests unitaires réussis, 5 ignorés ; 2 tests d'intégration (`tests/critical_flows.rs`) réussis |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 45 + 1 réussis |
| `for f in quark-tauri/ui/*.js; do node --check "$f"; done` | OK |
| `node --test ui-tests/*.test.mjs` | 122 verts |
| `tools/check-version.sh` | `Version alignée : 3.6.1` |
| Build Tauri debug | OK ; `--version` = `Quark 3.6.1` |
| `tools/ui-screenshots.sh --update` (Xvfb) | 11 références mises à jour, `Captures de l'interface : OK (11)` |
| `tools/check-flatpak.sh` (manifeste épinglé sur `006b481`) | OK : manifeste, sources Cargo, metainfo, desktop et icône cohérents ; `desktop-file-validate`, `appstreamcli` et `flatpak-builder-lint` absents localement (couverts par la CI flatpak verte) |

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| CI GitHub Actions sur `006b481` (commit de release) | wiki et pages verts ; Rust et flatpak en échec attendu avant l'épinglage du manifeste ; perf et visual annulés par le push suivant |
| CI GitHub Actions sur `f674937` (commit épinglé) | Rust, perf, visual et flatpak verts |
| Workflow `release` sur `v3.6.1` (run `50819236433`) | vert : jobs `test` et `build` réussis |
| Release GitHub `v3.6.1` | publiée le 2026-12-21 à 14:33 UTC, non brouillon, non pré-release, 12 assets, https://github.com/Matheotaku4/Quark/releases/tag/v3.6.1 |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign (vérifiées avec `quark::update::verify_signature` et `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.6.1` |
| `.deb` : `Package: quark`, `Version: 3.6.1`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.6.1` |
| AppImage (`APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.6.1` |
| Flatpak | somme et signature vérifiées ; le workflow `release` l'installe et contrôle `flatpak run --version` (job vert) ; bundle non installé localement (Flatpak absent) |
| `tools/update-aur-checksums.sh 3.6.1` | sommes AUR mises à jour depuis la release (archive `223c25c4…`, licence `a6efc91b…`) |
| Lancement graphique local | captures sous Xvfb et interactions `--demo` contrôlées ; la session graphique réelle complète reste celle de `docs/verification/3.4.2/README.md` |

Le manifeste Flatpak est épinglé sur `006b481cf7e6f459f94058320d63639f4c88f8d6`
(commit de release 3.6.1) et le tag `v3.6.1` pointe sur
`f6749377fa66a9754f2709a4d88f8508e9f140ed`.

## Suites

- Les contrôles manuels de comptes et de session graphique réelle restent ceux
  de `docs/verification/3.4.2/README.md`.
- Le budget d'exécution dynamique demandé par l'audit 3.5.0 reste en place.
