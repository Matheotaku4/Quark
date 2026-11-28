# Vérification 2.2.6

## Symptômes reproduits

1. Réglages → **Boutiques & outils** : la page ne change pas.
2. **Mes jeux** → **Comptes** : rien ne s'ouvre.

## Cause

`providersSettings()` appelait `accountBadge` et `toolRow` sans qu'elles soient
définies. Le rendu levait une `ReferenceError`, donc le clic restait sans effet.
L'onglet pouvait aussi rester sur « Chargement » si les données arrivaient après
l'ouverture des réglages.

## Correctif

- Ajout du rendu des comptes et des outils, avec les actions attendues :
  identifiants Steam, clé itch.io, connexion/déconnexion Epic et GOG,
  installation d'un outil manquant.
- Listes absentes ou partielles tolérées.
- `providersLoad()` rafraîchit aussi l'onglet des réglages quand les données
  arrivent après son ouverture.
- Le bouton **Comptes** de **Mes jeux** relance le chargement avant l'affichage.

## Contrôles exécutés

```text
$ node --check quark-tauri/ui/*.js
$ node --test ui-tests/*.test.mjs
✔ 5 tests, 0 échec
```

Le test `ui-tests/providers-settings.test.mjs` rend la page avec deux comptes et
deux outils, vérifie les boutons d'action, puis recommence avec une réponse
partielle.

## Interface

Les pastilles « Hérité » sont retirées des réglages d'un jeu ; le bouton
**Défaut** reste disponible. Aucune maquette, navigation ou style de
bibliothèque modifié. L'ajout CSS se limite à l'alignement des boutons dans une
ligne de compte.
