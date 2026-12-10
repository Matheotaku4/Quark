# Quark 2.4.15 — sauvegardes Ludusavi et sessions simultanées

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Sessions simultanées

`ludusavi wrap` relit la configuration à la fin de la partie pour écrire la
sauvegarde. Depuis 2.4.14, `write_config` la régénérait avec une seule entrée :
le jeu qui démarrait. Un deuxième lancement effaçait donc le premier jeu, et sa
sauvegarde échouait avec `No info for these games` et le code de sortie 1.

Quark conserve maintenant les entrées valides des autres jeux. Une entrée est
gardée seulement si elle contient exactement `name`, `winePrefix` (liste non
vide de chaînes) et `integration: extend`. Les entrées invalides des versions
antérieures à 2.4.6 sont retirées. Les doublons de nom sont fusionnés, l'ordre
relatif est conservé, et le jeu lancé est réécrit en dernier.

La liste est plafonnée à 200 entrées : les plus anciennes disparaissent avant le
jeu courant. Une configuration inchangée n'est pas réécrite, et
`config.yaml.bak` n'est jamais écrasé.

## Vérifications

- `cargo test --locked` : 453 tests verts, 5 ignorés.
- `cargo fmt --all -- --check` et
  `cargo clippy --all-targets --locked -- -D warnings` passent.
- `node --test ui-tests/*.test.mjs` : 56 tests verts.
- `tools/check-version.sh` confirme la version 2.4.15 partout.
