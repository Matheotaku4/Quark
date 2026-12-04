# Quark 2.2.9 — manette, sauvegardes et fin de session

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Corrections

- **La manette ne touche plus à la partie.** Quark ignore les événements quand
  la fenêtre n'a pas le focus ou qu'un jeu tourne. Le bouton « play » ouvre une
  confirmation d'arrêt au lieu de tuer le jeu, et une direction tenue répète le
  déplacement.
- **Les sauvegardes automatiques reviennent.** Les instantanés Ludusavi avant
  lancement et après la session, ainsi que la synchronisation cloud à la sortie
  du jeu et après une installation, sont branchés.
- **Une bibliothèque illisible le dit.** Un bandeau affiche l'erreur et le
  chemin de la configuration, et aucun enregistrement n'écrase le fichier.
- **Le scan de dossier est honnête.** Les jeux déjà présents sont marqués et
  décochés, le plafond de 50 résultats est annoncé, et l'ajout utilise la liste
  affichée au lieu de relancer un scan qui décalait les index.
- **Plus de jeu orphelin.** Quitter le champ Nom ne crée plus de fiche ; la
  recherche Steam part à la validation du formulaire.
- **Les erreurs réseau expirent.** Un échec de médias, succès, actualités ou
  extras est retenté, et changer une clé API ou un compte de boutique vide les
  caches.
- **Le russe revient.** La racine du catalogue existe avant ses compléments, ce
  qui restaure `pv.*`, `web.*`, `scan.*` et le bandeau de bibliothèque.
- **Fin de session plus sûre.** Le groupe de processus est suivi, Proton utilise
  `waitforexitandrun`, le temps de jeu est enregistré chaque minute, le jeu
  ignore `SIGPIPE` à la fermeture des journaux, et l'arrêt passe par `SIGTERM`
  puis `SIGKILL`.
- **Clavier et sortie.** `Ctrl+Q` quitte, `Ctrl+F` ouvre la recherche, Entrée
  sur un bouton focalisé ne lance plus le jeu, et le menu Deck ferme vraiment
  Quark.

## Changements

- La langue de l'interface suit la locale du bureau au premier lancement.
- Les clés API Steam et itch.io sont masquées dans les formulaires.
- Les tailles de sauvegarde utilisent o/Ko/Mo/Go en français et B/KB/MB/GB
  dans les autres langues.
- Les dossiers de sauvegarde personnalisés sont listés et peuvent être retirés.

## Vérifications

- `cargo test --locked` : 369 tests verts, 3 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 17 tests verts.
- `cargo clippy --all-targets --locked -- -D warnings` passe sur les deux crates.
- `node --test ui-tests/*.test.mjs` : 12 tests verts.
- `node --check` passe sur les fichiers JavaScript modifiés.
- Les catalogues i18n se chargent avec les six racines et les clés russes.
- `tools/check-version.sh` confirme la version 2.2.9 partout.

L'interface n'a pas été lancée : l'environnement n'a ni serveur X ni mpv. Le
parcours manuel reste à faire sur une machine de bureau.
