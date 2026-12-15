# Vérification de Quark 3.3.1

Date : 2026-12-14.

## Corrections vérifiées

- Planificateur de sauvegardes actif aussi quand Quark démarre seulement dans
  la zone de notification.
- Verrou global des sauvegardes et refus d'une destination située dans un
  dossier sauvegardé.
- Contrôle des orphelins au démarrage sans calcul de taille ; les tailles
  restent dans **Disque**, à la demande.
- Suppression refusée pour un dossier qui n'est pas un préfixe Wine.
- Descriptions limitées à 2 000 caractères et URL d'images limitées.
- Recommandations limitées aux jeux déjà joués.
- Guide des extensions (fournisseurs) et page **Réglages** du wiki complétés.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --check` | OK |
| `cargo clippy -p quark --locked --all-targets -- -D warnings` | OK |
| `cargo test -p quark --locked` | OK |
| `cargo check --manifest-path quark-tauri/Cargo.toml --locked` | OK |
| `node --test ui-tests/*.test.mjs` | OK |
| `tools/check-version.sh` | `Version alignée : 3.3.1` |

Fiche rétroactive : les commandes ont été exécutées lors de la sortie de cette
version et n'ont pas été rejouées depuis.

## Contrôles manuels restants

1. Démarrer Quark seulement dans la zone de notification, attendre une
   sauvegarde planifiée et vérifier que la copie est créée.
2. Lancer deux sauvegardes en même temps (planifiée et **Sauvegarder
   maintenant**) et vérifier qu'elles passent l'une après l'autre.
3. Placer la destination des sauvegardes dans un dossier sauvegardé et vérifier
   l'avertissement.
4. Vérifier la fenêtre des orphelins au démarrage (sans taille) puis la
   suppression d'un préfixe Wine et le refus d'un dossier ordinaire.
