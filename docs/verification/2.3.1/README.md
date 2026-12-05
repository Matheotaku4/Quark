# Vérification de Quark 2.3.1

Date : 2026-12-04.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | OK |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | OK |
| `cargo test --workspace --locked` | 405 verts, 3 ignorés |
| `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` | OK |
| `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` | OK |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 17 verts |
| `cargo build --manifest-path quark-tauri/Cargo.toml --release --locked` | OK |
| `node --check quark-tauri/ui/*.js` | OK |
| `node --test ui-tests/*.test.mjs` | 12 verts |
| `tools/check-version.sh` | `Version alignée : 2.3.1` |

## Tests ajoutés

- `igdb::tests` : correspondance de titre, faux positifs, conversion des URL
  d'images, dates Unix, AppID Steam externe, médias et identifiants requis.
- `rawg::tests` : correspondance de titre et faux positifs.
- `update::tests::les_anciennes_archives_de_mise_a_jour_sont_supprimees`.
- `ui-tests/i18n.test.mjs` : clés IGDB présentes dans les six langues.

## Contrôles manuels restants

1. Configurer un vrai Client ID et un vrai secret Twitch/IGDB, puis ouvrir un
   jeu non Steam : la fiche doit afficher l'ID IGDB, une couverture et des
   captures ou une bande-annonce.
2. Configurer une vraie clé RAWG sur un autre jeu non Steam : l'ID RAWG doit
   être déterminé sans recherche manuelle.
3. Vérifier qu'un titre proche (`Hades` contre `Hades II`) ne choisit pas la
   mauvaise fiche ; corriger avec le champ ID si nécessaire.
4. Installer une mise à jour réelle : le dossier
   `~/.local/share/quark/updates/` doit être vide après le redémarrage, tandis
   que l'ancien binaire reste à côté du nouveau jusqu'au lancement suivant.
