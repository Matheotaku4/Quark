# Vérification de Quark 3.2.0

Date : 2026-12-14.

## Contenu vérifié

- **Sauvegardes planifiées** : quotidiennes ou hebdomadaires, nombre de copies
  conservées, réglage actif ou non.
- **Manettes non-Xbox** : familles DualSense, Switch Pro et génériques, glyphes
  de boutons adaptés.
- **Mode console** : Big Picture au démarrage, navigation complète à la manette,
  clavier virtuel, barre de recherche utilisable à la manette.
- **Dépendances système** : vérification au démarrage, bandeau et guide avec
  commandes d'installation par distribution.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo clippy -p quark --locked --all-targets -- -D warnings` | OK |
| `cargo test -p quark --locked` | OK |
| `cargo check --manifest-path quark-tauri/Cargo.toml --locked` | OK |
| `node --test ui-tests/*.test.mjs` | OK |
| `tools/check-version.sh` | `Version alignée : 3.2.0` |

Fiche rétroactive : les commandes ont été exécutées lors de la sortie de cette
version et n'ont pas été rejouées depuis.

Les vérifications d'interface ont été faites dans le harnais navigateur simulé
local ; les captures ne sont pas versionnées dans le dépôt.

## Contrôles manuels restants

1. Planifier une sauvegarde quotidienne, attendre l'heure prévue, vérifier la
   copie et la rotation du nombre de copies conservées.
2. Brancher une manette DualSense ou Switch Pro : nom, glyphes et navigation
   dans la bibliothèque, les réglages et Big Picture.
3. Ouvrir le clavier virtuel et chercher un jeu à la manette sans blocage sur
   la barre de recherche.
4. Masquer une dépendance système (par exemple `gamemoderun`) et vérifier le
   bandeau et la commande d'installation proposée.
5. Lancer Quark avec une vraie session graphique et une manette physique.
