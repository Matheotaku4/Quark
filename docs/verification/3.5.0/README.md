# Vérification de Quark 3.5.0

Date : 2026-12-19. Périmètre : recherche de sites entièrement déclarative dans
l'extension, comparaison visuelle portable, découpage des modules, documentation
et préparation de la release 3.5.0.

## Changements couverts

- **Recherche de sites.** Drivers génériques `json`, `html` et `flow` dans
  `src/game_search/` ; les sept drivers intégrés sont supprimés. L'extension
  officielle passe en 2.0.0 (manifeste, README et site), poussée sur
  `Quark-sites-extension` au commit `ae5b6c7`.
- **Captures portables.** Comparaison par blocs de 24 px (tolérance 24, zéro
  bloc autorisé, écart moyen ≤ 1,5) ; `UI_SHOT_ENGINE=pixel` garde l'ancienne
  comparaison. Affiches de démo dessinées sur canvas avec Archivo embarquée ;
  référence `ui-tests/reference/ui/store.png` régénérée.
- **Modules découpés.** `src/mods.rs`, `src/game_search.rs`,
  `quark-tauri/src/providers.rs`, `quark-tauri/src/features.rs` et
  `quark-tauri/src/extras.rs` sont remplacés par des répertoires de
  sous-modules ; commandes Tauri et API publique inchangées. Les tests Node qui
  lisaient ces fichiers plats lisent maintenant les répertoires.
- **Documentation.** Sommaire du README, retrait des anciens « What's new » du
  README et de la page d'accueil du wiki, mises à jour de `CHANGELOG.md`,
  `docs/release-notes.md`, `docs/extensions/*`, `wiki/Library-and-Views.md`,
  `flatpak/README.md`, `site/index.html`, du metainfo et des six traductions de
  la fenêtre Nouveautés.

## Résultats locaux

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` et fmt Tauri | OK |
| Clippy cœur et Tauri (`--all-targets --locked -- -D warnings`) | OK |
| `cargo test --locked` | 605 réussis, 5 ignorés ; 2 tests de flux réussis |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 45 + 1 réussis |
| `for f in quark-tauri/ui/*.js; do node --check "$f"; done` | OK |
| `node --test ui-tests/*.test.mjs` | 113 verts |
| `tools/check-version.sh` | `Version alignée : 3.5.0` |
| Build Tauri debug | OK ; `--version` = `Quark 3.5.0` |
| `tools/ui-screenshots.sh` (11 écrans, métrique portable) | OK (11) ; 0 bloc au-delà de 24, écart maximal 17,6, moyenne maximale 0,80 ; `store` identique après régénération de la référence |
| Extension officielle 2.0.0 | manifeste identique à `src/testdata/sites/quark-sites.json` ; poussée au commit `ae5b6c7` |

Le rendu local utilise le WebKitGTK 2.52.6 du sysroot et un affichage Xvfb
1360×860, avec la police Archivo embarquée. La comparaison pixel exacte n'est
plus utilisée par défaut ; le moteur `UI_SHOT_ENGINE=pixel` reste disponible.

## Contrôles après publication

À compléter après le commit final : CI GitHub Actions, épinglage du manifeste
Flatpak, workflow `release` sur `v3.5.0`, contrôle des 12 assets et sommes AUR.
Les contrôles manuels de comptes et de session graphique réelle restent ceux de
`docs/verification/3.4.2/README.md`.
