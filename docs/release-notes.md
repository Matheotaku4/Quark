# Quark 2.4.14 — configuration Ludusavi réparée

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Configuration régénérée

Quark n'ajoute plus son jeu à une configuration Ludusavi existante : il
régénère entièrement `~/.local/share/quark/ludusavi/config.yaml` à chaque
lancement. Le fichier ne contient que `backup.path`, `restore.path` et une
entrée `customGames` pour le jeu lancé, avec `winePrefix` en liste et
`integration: extend`.

Les versions antérieures à 2.4.6 écrivaient `winePrefix` et `installDir` comme
de simples chaînes et ajoutaient la clé `executables`. Une seule de ces entrées
suffisait à faire répondre `Error: The config file is invalid.` à Ludusavi, qui
refusait ensuite de lancer tous les jeux. Ces entrées ne sont plus conservées.

Avant de remplacer une configuration différente, Quark en garde une copie dans
`config.yaml.bak`. Cette copie n'est jamais écrasée par une exécution suivante.
L'écriture passe par un fichier temporaire suivi d'un renommage.

## Erreurs de sauvegarde lisibles

Le message d'échec de la sauvegarde de secours reprend les trois premières
lignes non vides de Ludusavi, séparées par ` | `, sur 400 caractères au plus.
La ligne qui nomme le champ fautif, auparavant perdue, est maintenant visible.
La sortie complète est écrite dans `~/.local/share/quark/ludusavi.log` ; la
sortie de `ludusavi wrap` reste dans le `session.log` du jeu.

## Vérifications

- `cargo test --locked` : 449 tests verts, 5 ignorés.
- `cargo fmt --all -- --check` et
  `cargo clippy --all-targets --locked -- -D warnings` passent.
- `node --test ui-tests/*.test.mjs` passe.
- `tools/check-version.sh` confirme la version 2.4.14 partout.
