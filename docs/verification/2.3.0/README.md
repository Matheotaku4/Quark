# Vérification de Quark 2.3.0

Date : 2026-12-04. Environnement : Debian 13 (trixie), Rust stable, Node.js.

## Commandes exécutées

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | OK |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | OK |
| `cargo test --workspace --locked` | 395 verts, 3 ignorés |
| `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` | OK |
| `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` | OK |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 17 verts |
| `node --check quark-tauri/ui/*.js` | OK |
| `node --test ui-tests/*.test.mjs` | 12 verts |
| `cargo build --release --locked --manifest-path quark-tauri/Cargo.toml` | OK |
| `quark-tauri/target/release/quark-tauri --version` | `Quark 2.3.0` |
| `quark-tauri/target/release/quark-tauri --doctor` | Aucun blocage signalé |
| `tools/check-version.sh` | `Version alignée : 2.3.0` |

## Tests automatisés ciblés

- GOG : préfixe non initialisé refusé, chemins de sauvegarde résolus et
  mémorisés, chemin manuel accepté.
- RAWG : clé absente refusée avec un message clair, recherche et association
  d'une fiche.
- Installateurs : `.exe` lancé dans le préfixe, `.msi` sans `msiexec.exe`
  refusé, annulation et journal.
- Profils : application sans toucher au préfixe ni à l'exécutable, refus d'un
  nom dupliqué.
- Entretien : cache non Steam géré par Quark, préfixe référencé non orphelin,
  chemin hors racine refusé.
- Tray : jeux récents triés, limités, sans exécutable manquant ni édition
  absente.

## Contrôles manuels restants

Ces contrôles demandent une session graphique et des données réelles ; ils
n'ont pas pu être exécutés dans le conteneur de vérification.

- **Tray.** Clic gauche : afficher ou masquer Quark. Clic droit : menu avec
  « Ouvrir Quark », « Jeux récents » et « Fermer Quark ». Le sous-menu ne doit
  apparaître que si un jeu récent est disponible.
- **Installateur graphique.** Choisir un `.exe` puis un `.msi`, vérifier le
  journal, l'annulation et le sélecteur d'exécutable.
- **RAWG.** Saisir une vraie clé, rechercher un jeu non Steam, associer une
  fiche et vérifier l'attribution et les visuels.
- **GOG.** Utiliser un vrai préfixe GOG initialisé, détecter les sauvegardes,
  puis vérifier le repli manuel sur un préfixe absent.
- **Entretien.** Sur une bibliothèque réelle, vérifier la liste des préfixes
  orphelins, le contrôle d'un jeu et la suppression d'un cache.
