# Quark 2.4.0 — installation des portages Recomp et des mods Thunderstore

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **Installer un portage RecompLauncher.** Le catalogue expose maintenant les
  assets Linux, leur nom et leur somme SHA-256. Le bouton « Installer »
  télécharge la dernière release GitHub, vérifie l'archive, l'extrait dans
  `~/Games/Quark Recomp`, détecte l'exécutable et ajoute le jeu à la
  bibliothèque. Les métadonnées (auteur, description, genre, tags) suivent.
- **Installer un mod Thunderstore.** Les cartes affichent les dépendances et un
  bouton « Installer ». Quark télécharge l'archive, l'extrait dans le dossier du
  jeu, place les DLL seules dans `BepInEx/plugins/<mod>`, écrit un manifeste
  local et permet une désinstallation propre. Les dépendances directes sont
  installées automatiquement.
- **Cache RecompLauncher enrichi.** Les fiches gardent l'auteur, les
  fonctionnalités, le genre, les assets et le point d'entrée. Un cache créé par
  une version précédente est rafraîchi automatiquement.

## Corrections et robustesse

- **Ludusavi reste sans fenêtre en fin de partie.** Le titre du jeu est toujours
  passé après `--`. Un titre qui ressemble à une option, comme `--gui`, ne peut
  plus être interprété par Ludusavi et ouvrir son interface. Le manifeste est
  rafraîchi avec `--try-manifest-update`, sans bloquer hors-ligne.
- **Extraction sûre.** Les archives zip, tar et tar.gz refusent les chemins
  absolus, les remontées `..`, les liens symboliques et les parents symlinkés.
- **Téléchargements bornés.** Les releases Recomp sont limitées à 2 Gio et les
  mods à 512 Mio ; les hôtes doivent être publics et en HTTPS.
- **Nouvelles commandes Tauri.** `recomp_install`, `mod_install`,
  `mod_uninstall` et `mod_list_installed` sont déclarées et autorisées par la
  capability.

## Vérifications

- `cargo test --workspace --locked` : 419 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 16 tests verts.
- `node --test ui-tests/*.test.mjs` : 22 tests verts.
- `tools/check-version.sh` confirme la version 2.4.0 partout.
- Installation réelle vérifiée avec `BepInEx-BepInExPack` (Thunderstore) et la
  dernière release Linux de Dusklight (GitHub).
