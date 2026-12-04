# Vérification 2.2.9

## Contrôles exécutés

```text
$ cargo test --locked
test result: ok. 369 passed; 0 failed; 3 ignored
$ cargo test --manifest-path quark-tauri/Cargo.toml --locked
test result: ok. 16 passed; 0 failed
test result: ok. 1 passed; 0 failed
$ cargo clippy --all-targets --locked -- -D warnings
(aucune sortie)
$ cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings
(aucune sortie)
$ cargo fmt --all --check
(aucune sortie)
$ cargo fmt --manifest-path quark-tauri/Cargo.toml --check
(aucune sortie)
$ for f in quark-tauri/ui/*.js; do node --check "$f"; done
(aucune sortie)
$ node --test ui-tests/*.test.mjs
ℹ tests 12
ℹ pass 12
ℹ fail 0
$ tools/check-version.sh
Version alignée : 2.2.9
$ cargo build --release --locked --manifest-path quark-tauri/Cargo.toml
Finished `release` profile [optimized] target(s)
$ ./quark-tauri/target/release/quark-tauri --version
Quark 2.2.9
$ ./quark-tauri/target/release/quark-tauri --doctor | head -3
Quark 2.2.9
Système : linux x86_64
Affichage : aucun (mode console)
```

Les catalogues i18n sont chargés dans un contexte Node : les six racines
existent et les clés russes `pv.*`, `web.*`, `scan.*`, `load.title` et
`saves.removeFolder` sont présentes.

## Non vérifié ici

L'environnement de rédaction n'a ni serveur X ni mpv : l'interface ne peut pas
être lancée. Sur une machine de bureau :

```text
$ cargo run -p quark -- --demo
```

Parcours à refaire à la main :

1. Lancer un jeu, vérifier l'instantané Ludusavi avant le lancement puis la
   sauvegarde et la synchro cloud à la sortie.
2. Utiliser la manette pendant une partie : Quark ne doit rien recevoir.
   Appuyer sur « play » hors partie : une confirmation s'ouvre.
3. Scanner un dossier contenant des jeux déjà ajoutés : ils sont marqués et
   décochés ; le plafond de 50 est annoncé.
4. Rendre la configuration illisible : le bandeau affiche le chemin et aucun
   enregistrement n'écrase le fichier.
5. Changer de langue en russe : les clés `pv.*`, `web.*`, `scan.*` et
   `load.title` restent présentes après un redémarrage.
