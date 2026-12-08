# Quark 2.4.5 — overlay Epic et synchronisation cloud fiabilisée

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Overlay Epic (EOS)

- **Accessible dans les réglages.** Une ligne « Overlay Epic (EOS) » dans
  Paramètres → Boutiques & outils affiche l'état et lance l'installation avec la
  même progression qu'une installation de jeu.
- **Activé au lancement.** Avant de démarrer un jeu Epic, Quark active l'overlay
  dans le préfixe Wine quand il est installé. Un échec est écrit dans le journal
  de session et ne bloque jamais la partie.
- **Maj+F3 en jeu.** L'overlay installé peut être ouvert avec son raccourci
  habituel, sans quitter Quark.

## Synchronisation Epic

- **Préfixe transmis à Legendary.** La synchronisation reçoit désormais le
  `WINEPREFIX` réel du jeu, y compris le sous-dossier `pfx` d'un préfixe Proton.
  Legendary ne retombe plus sur `~/.wine` et ne saute plus le jeu en silence.
- **Chemin non résolu signalé.** Une sortie contenant « unprocessed variables »,
  « has not been set » ou « skipping » produit une erreur claire : « chemin de
  sauvegarde Epic non résolu : choisis un dossier ».

## Synchronisation avant lancement

- **Le cloud reprend le dessus.** Avant de lancer un jeu Epic ou GOG, Quark
  télécharge les sauvegardes cloud sans jamais remonter la copie locale
  (`--skip-upload`).
- **Délai court.** Cette synchro descendante est limitée à 45 secondes. En cas
  d'échec ou de dépassement, le jeu démarre quand même et une notice d'erreur
  apparaît.
- **Synchro complète conservée.** La synchronisation dans les deux sens reste
  exécutée après la session et après une installation.

## Erreurs et conflits

- **Plus d'échec silencieux.** Une synchronisation de fond qui échoue affiche
  une notice d'erreur au lieu de disparaître sans trace.
- **Conflit GOG explicite.** La sortie « in conflict » de gogdl devient une
  erreur « conflit de sauvegarde GOG : lance une synchro forcée depuis la fiche
  du jeu », et l'horodatage de synchronisation n'est pas mis à jour.

## Vérifications

- `cargo test --locked` : 428 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 19 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 51 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.5 partout.
