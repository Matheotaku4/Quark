# Quark 2.4.16 — configuration Ludusavi sérialisée

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Configuration Ludusavi verrouillée

Depuis 2.4.15, `write_config` garde les entrées valides des autres jeux pour
que deux sessions simultanées conservent leurs sauvegardes. Il restait une
fenêtre : deux jeux lancés à quelques millisecondes d'écart pouvaient lire le
même ancien `config.yaml`, calculer chacun leur liste, puis écrire l'un après
l'autre. Le dernier effaçait l'entrée de l'autre, et la sauvegarde du premier
jeu échouait avec `No info for these games`.

`write_config` prend maintenant un verrou de processus pour tout son cycle :
lecture de l'ancien fichier, conservation des entrées, copie `config.yaml.bak`,
écriture et renommage atomique. Le verrou est libéré avant l'exécution de
Ludusavi : `wrap` et `backup` ne le tiennent jamais, et aucune fonction appelée
sous le verrou ne le reprend. Un verrou empoisonné par une panique est récupéré
sans propager la panique.

Le contenu écrit ne change pas : même ordre, même plafond de 200 entrées, même
validation, même règle « n'écrire que si le contenu change ».

## Vérifications

- `cargo test --locked` : 454 tests verts, 5 ignorés.
- Test `des_lancements_simultanes_ne_perdent_aucune_entree` : 16 threads
  partent ensemble et gardent leurs 16 entrées. Vingt exécutions de suite
  passent ; sans le verrou, les vingt échouent.
- `cargo fmt --all -- --check` et
  `cargo clippy --all-targets --locked -- -D warnings` passent.
- `node --test ui-tests/*.test.mjs` : 56 tests verts.
- `tools/check-version.sh` confirme la version 2.4.16 partout.
