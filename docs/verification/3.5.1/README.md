# Vérification de Quark 3.5.1

Date : 2026-12-20. Périmètre : sélecteur de préfixe aligné sur le choix de
l'exécutable, retrait de `pick_prefix_folder` et de `tauri-plugin-dialog`.

## Changements couverts

- **Sélecteur de préfixe.** Dans les réglages d'un jeu, le bouton de choix du
  préfixe appelle `pick_folder` (`rfd`), comme le choix de l'exécutable ;
  annuler ne change rien et « Automatique » vide le champ.
- **Nettoyage.** `pick_prefix_folder` est retiré de
  `quark-tauri/src/features/settings.rs`, `main.rs`, `build.rs` et des
  capacités (`allow-pick-prefix-folder` et `dialog:default` retirés).
  `tauri-plugin-dialog` est retiré de `quark-tauri/Cargo.toml` et de
  `main.rs` ; `quark-tauri/Cargo.lock` et `flatpak/cargo-sources.json` sont
  régénérés sans ce plugin.
- **Tests et documentation.** `ui-tests/game-settings-redesign.test.mjs` vérifie
  `invoke("pick_folder")` et l'absence de `pick_prefix_folder`. `CHANGELOG.md`,
  `docs/release-notes.md`, le metainfo, les six langues de la fenêtre
  Nouveautés, `wiki/Home.md`, `flatpak/README.md` et `site/index.html` passent
  en 3.5.1.

## Résultats locaux

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` et fmt Tauri | OK |
| Clippy cœur et Tauri (`--all-targets --locked -- -D warnings`) | OK |
| `cargo test --locked` | OK |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 45 + 1 réussis |
| `for f in quark-tauri/ui/*.js; do node --check "$f"; done` | OK |
| `node --test ui-tests/*.test.mjs` | 113 verts |
| `tools/check-version.sh` | `Version alignée : 3.5.1` |
| Build Tauri debug | OK ; `--version` = `Quark 3.5.1` |
| `tools/check-flatpak.sh` (manifeste épinglé sur `83c0b94`) | OK ; validateurs externes absents localement, couverts par la CI flatpak verte |

## Contrôles après publication

| Contrôle | Résultat |
| --- | --- |
| CI GitHub Actions sur `f33a1b0` | Rust, flatpak, visual, perf et pages verts |
| Workflow `release` sur `v3.5.1` (run `50683311906`) | vert : jobs `test` et `build` réussis |
| Release GitHub `v3.5.1` | publiée le 2026-12-20 à 21:58 UTC, non brouillon, non pré-release, 12 assets |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signatures minisign (vérifiées avec `quark::update::verify_signature` et `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.5.1` |
| `.deb` : `Package: quark`, `Version: 3.5.1`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.5.1` |
| AppImage (`APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.5.1` |
| Flatpak | somme et signature vérifiées ; le workflow `release` l'installe et contrôle `flatpak run --version` (job vert) ; bundle non installé localement (Flatpak absent) |
| `tools/update-aur-checksums.sh 3.5.1` | sommes AUR mises à jour depuis la release (archive `268da746…`, licence `a6efc91b…`) |
| Lancement graphique `--demo` local | non refait : Xvfb absent de la VM de vérification ; le build local et le workflow `release` sont verts |

Le manifeste Flatpak est épinglé sur `83c0b94` (commit de release 3.5.1) et le
tag `v3.5.1` pointe sur `f33a1b0`.
