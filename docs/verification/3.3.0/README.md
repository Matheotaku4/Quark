# Vérification de Quark 3.3.0

Date : 2026-12-14.

## Contenu vérifié

- **Fournisseurs de métadonnées** : images, descriptions et notes déclarés par
  une extension, affichés dans **Métadonnées étendues** sur la fiche.
- **CSS personnalisé** : 64 Ko maximum, appliqué après les styles de Quark,
  boutons **Appliquer** et **Réinitialiser**.
- **Recommandations locales** : jeux proches de la bibliothèque, sur la fiche
  d'un jeu.
- **Préfixes orphelins** : âge, taille, liste dans l'onglet **Disque**,
  confirmation avant suppression et contrôle au démarrage.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo clippy -p quark --locked --all-targets -- -D warnings` | OK |
| `cargo test -p quark --locked` | OK |
| `cargo check --manifest-path quark-tauri/Cargo.toml --locked` | OK |
| `node --test ui-tests/*.test.mjs` | OK |
| `tools/check-version.sh` | `Version alignée : 3.3.0` |

Fiche rétroactive : les commandes ont été exécutées lors de la sortie de cette
version et n'ont pas été rejouées depuis.

Vérifications d'interface effectuées dans le harnais navigateur simulé local
(captures non versionnées) : fenêtre des préfixes orphelins, recommandations
locales, métadonnées étendues, CSS personnalisé, onglet Extensions, onglet
Disque et fenêtre de nettoyage des orphelins.

## Contrôles manuels restants

1. Installer une extension avec un fournisseur d'images ou de descriptions et
   vérifier les résultats sur une fiche de jeu.
2. Appliquer un CSS personnalisé, redémarrer Quark, puis réinitialiser.
3. Vérifier les recommandations sur une bibliothèque réelle et un jeu peu joué.
4. Créer un préfixe orphelin de plus de 30 jours, redémarrer Quark, vérifier la
   fenêtre de confirmation et le nettoyage depuis l'onglet **Disque**.
