# Vérification de Quark 3.1.5

Date : 2026-12-14.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo clippy -p quark --locked --all-targets -- -D warnings` | OK |
| `cargo test -p quark --locked` | OK |
| `cargo check --manifest-path quark-tauri/Cargo.toml --locked` | OK |
| `node --test ui-tests/*.test.mjs` | OK |
| `tools/check-version.sh` | `Version alignée : 3.1.5` |

Fiche rétroactive : les commandes ont été exécutées lors de la sortie de cette
version et n'ont pas été rejouées depuis.

## Vérifications d'interface

Vérifications effectuées dans le harnais navigateur simulé local (captures non versionnées) :

- Boutique : cartes, filtres et barre de recherche sans débordement.
- Onglet **Sauvegardes** : pied de page sur une ligne, chemins longs repliés,
  barres de défilement des rails visibles.
- Section **Debugging** : lignes lisibles, boutons alignés.
- Onglet **Disque** : lignes propres et bouton **Analyser** utilisable après
  chaque scan.

## Tests ajoutés

- `backups::tests` : dossier de sauvegarde (7 tests).
- `providers::cloud_saves::tests` : synchro cloud GOG et Epic avec de faux
  préfixes (15 tests).

## Contrôles manuels restants

1. Compte GOG et compte Epic réels : connexion, bibliothèque et sauvegardes.
2. Synchro cloud entre deux machines, avec un vrai conflit.
3. Lancement graphique réel de l'application Tauri.
