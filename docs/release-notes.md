# Quark 2.4.7 — overlay Epic, sauvegardes cloud et boutiques fiabilisées

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Overlay Epic (EOS)

- **Installé avec le jeu.** Après une installation Epic, Quark installe
  l'overlay EOS avec la même progression qu'un téléchargement de jeu. Une erreur
  d'overlay n'annule pas l'installation du jeu et reste visible dans la fiche.
- **Activé au lancement.** Avant de démarrer un jeu Epic, Quark active l'overlay
  dans le préfixe Wine. Un préfixe qui n'a pas encore de `user.reg` est
  initialisé d'abord ; un échec est écrit dans le journal de session et ne
  bloque jamais la partie.
- **Réglages.** La ligne « Overlay Epic (EOS) » de Paramètres → Boutiques &
  outils affiche toujours l'état et lance l'installation.

## Synchronisation cloud

- **Préfixe Epic transmis.** Legendary reçoit le `WINEPREFIX` réel du jeu, y
  compris le sous-dossier `pfx` d'un préfixe Proton. Il ne retombe plus sur
  `~/.wine` et ne saute plus le jeu en silence.
- **Téléchargement avant lancement.** Avant un jeu Epic ou GOG, Quark
  télécharge la sauvegarde cloud sans remonter la copie locale
  (`--skip-upload`). La copie locale périmée ne peut plus écraser le cloud.
- **Délai de 45 secondes.** Cette synchro descendante est bornée. En cas
  d'échec ou de dépassement, le jeu démarre quand même et une notice d'erreur
  apparaît.
- **Erreurs visibles.** Une synchro de fond qui échoue affiche son message au
  lieu de disparaître. Un chemin Epic non résolu devient une erreur explicite.
- **Conflit GOG.** La sortie « in conflict » de gogdl devient une erreur
  « conflit de sauvegarde GOG : lance une synchro forcée depuis la fiche du
  jeu », et l'horodatage de synchronisation n'est pas mis à jour.

## Boutiques

- **Taille vérifiée avant téléchargement.** Quark refuse de lancer une
  installation Epic ou GOG dont la taille annoncée n'a pas pu être estimée.
- **Manifestes GOG imbriqués.** Un jeu installé dans un sous-dossier de pack ou
  dont le manifeste porte le `rootGameId` est reconnu comme installé.
- **Désinstallation au menu contextuel.** Un jeu Epic ou GOG installé propose
  directement sa désinstallation depuis la bibliothèque.

## Mods et interface

- **Pagination corrigée.** Le filtre « Tout » vide disparaît : les sources
  réelles restent seules, avec la recherche et les pages.
- **Nexus manuel.** Sans compte Premium, le bouton Télécharger ouvre la page du
  mod pour un téléchargement manuel au lieu d'afficher une erreur.
- **Logo au curseur.** La taille du logo se règle dans une boîte de dialogue
  avec un aperçu, sans poignées difficiles à saisir.

## Sauvegardes et ajout

- **Commande Ludusavi corrigée.** `backup` reçoit le titre en argument
  positionnel ; `--name` n'est plus envoyé et Ludusavi ne sort plus avec le code
  2.
- **Nom déduit.** L'ajout par installateur Windows accepte un nom vide et le
  déduit du fichier choisi.

## Vérifications

- `cargo test --locked` : 431 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 19 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 51 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.7 partout.
