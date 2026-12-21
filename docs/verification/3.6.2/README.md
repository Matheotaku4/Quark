# Vérification de Quark 3.6.2

Date : 2026-12-21. Périmètre : fusion de la page **En jeu** dans **Valeurs par
défaut**, regroupement de **Performances et outils** dans **Compatibilité**,
mise à jour de la documentation et préparation de la release.

## Changements couverts

- **Réglages « En jeu » réunis dans « Valeurs par défaut ».** La page `ingame`
  quitte `STABS` et `tabsDef()` dans `quark-tauri/ui/settings.js`. Ses trois
  cartes (Captures d'écran, Notifications, Sauvegardes cloud) sont ajoutées à
  la suite de `defaults` (Valeurs par défaut / Game defaults), après la carte
  des runtimes détectés. Les mots-clés de recherche de `ingame` rejoignent
  `SETTINGS_KEYWORDS.defaults` ; la recherche globale et la palette trouvent
  donc ces options dans la même page.
- **Performances et outils dans Compatibilité.** Dans
  `quark-tauri/ui/game-settings.js`, l'onglet `performance` quitte `tabs()` et
  le panneau `compatibility` rend `CompatibilityCard()` puis `PerformanceCard()`
  (GameMode, PRIME, PROTON_LOG, synchronisation Wine). Le panneau
  `data-gs-panel="performance"` est retiré ; la clé de traduction devenue
  inutile (`Performance & Tools`) est supprimée de `i18n-l10n.js`, comme
  l'exige le test des clés utilisées.
- **Documentation et traductions.** `CHANGELOG.md`, `docs/release-notes.md`,
  le metainfo, les six langues de la fenêtre Nouveautés (`i18n-extra.js` et
  `i18n-ru.js`), `README.md`, `wiki/Home.md`, `wiki/Settings.md`,
  `wiki/Getting-Started.md`, `wiki/Themes-and-Appearance.md`,
  `wiki/Library-and-Views.md`, `wiki/Stores-and-Saves.md`, `site/index.html`
  et `flatpak/README.md` sont à jour. Les mentions de la page **In game**
  renvoient maintenant vers **Game defaults**.
- **Captures de référence.** `settings-appearance.png` et
  `settings-defaults.png` sont régénérées sous Xvfb (barre latérale sans
  **En jeu**, nouvelle page **Valeurs par défaut**). Les deux captures ont été
  contrôlées visuellement, puis les 11 captures ont été comparées aux
  références avec 0 bloc d'écart.

## Résultats locaux

| Commande | Résultat |
| --- | --- |
| `for f in quark-tauri/ui/*.js; do node --check "$f"; done` | OK |
| `node --test ui-tests/*.test.mjs` | 125 verts, dont `version-3-6-2.test.mjs` (regroupements et Nouveautés 3.6.2) |
| `tools/check-version.sh` | `Version alignée : 3.6.2` |
| Build Tauri debug | OK ; `--version` = `Quark 3.6.2` |
| `tools/ui-screenshots.sh --update --only settings-appearance` et `--only settings-defaults` (Xvfb) | références mises à jour |
| `tools/ui-screenshots.sh` (Xvfb) | 11/11 identiques, 0 bloc d'écart |
| `tools/check-flatpak.sh` (manifeste épinglé sur `422b5bf`) | OK : manifeste, sources Cargo, metainfo, desktop et icône cohérents ; `desktop-file-validate`, `appstreamcli` et `flatpak-builder-lint` absents localement (couverts par la CI flatpak verte) |
| Tests Rust, format et clippy | non relancés localement : aucun code Rust modifié ; la CI `Rust` verte sur `654db8d` exécute `cargo fmt --check`, clippy, tests cœur et Tauri, tests Node et `cargo deny` |

La modale de réglages d'un jeu n'a pas de capture de référence dédiée : le
panneau **Compatibilité** fusionné est couvert par `version-3-6-2.test.mjs`
(ordre des cartes, absence de l'onglet et du panneau `performance`) et par la
CI `Rust` (Interface et Tauri) ; il n'a pas été ouvert à l'écran localement.

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| CI GitHub Actions sur `422b5bf` (commit de release) | wiki et pages verts ; Rust en échec attendu avant l'épinglage du manifeste ; flatpak, perf et visual annulés par le push suivant |
| CI GitHub Actions sur `654db8d` (commit épinglé) | Rust, perf, visual et flatpak verts |
| Workflow `release` sur `v3.6.2` | premier essai (run `50835708422`) bloqué sur `apt-get` à l'étape « Dépendances système Tauri », annulé puis relancé ; run `50839886066` vert : jobs `test` et `build` réussis |
| Release GitHub `v3.6.2` | publiée le 2026-12-21 à 16:17 UTC, non brouillon, non pré-release, 12 assets, https://github.com/Matheotaku4/Quark/releases/tag/v3.6.2 |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign (vérifiées avec `quark::update::verify_signature` et `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.6.2` |
| `.deb` : `Package: quark`, `Version: 3.6.2`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.6.2` |
| AppImage (`APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.6.2` |
| Flatpak | somme et signature vérifiées ; le workflow `release` l'installe et contrôle `flatpak run --version` (job vert) ; bundle non installé localement (Flatpak absent) |
| `tools/update-aur-checksums.sh 3.6.2` | sommes AUR mises à jour depuis la release (archive `cc263b82…`, licence `a6efc91b…`) |
| Lancement graphique local | captures sous Xvfb et contrôle visuel des deux écrans de réglages modifiés ; la session graphique réelle complète reste celle de `docs/verification/3.4.2/README.md` |

Le manifeste Flatpak est épinglé sur `422b5bf51b238c26a968fda9b0cd784a0193c74e`
(commit de release 3.6.2) et le tag `v3.6.2` pointe sur
`654db8df064374a4d2388931cc045b92ca0221ac`.

## Suites

- Les contrôles manuels de comptes et de session graphique réelle restent ceux
  de `docs/verification/3.4.2/README.md`.
- Le budget d'exécution dynamique demandé par l'audit 3.5.0 reste en place.
