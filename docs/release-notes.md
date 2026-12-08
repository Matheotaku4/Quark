# Quark 2.4.4 — mods, sauvegardes centralisées et thèmes d'extension

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Mods

- **Détection automatique.** L'onglet Mods reconnaît les identifiants
  GameBanana et Nexus d'un jeu et les conserve dans la fiche.
- **Téléchargement GameBanana.** L'archive est téléchargée puis extraite dans
  le dossier de mods du jeu, jamais à la racine de l'installation.
- **Nexus conditionnel.** Le téléchargement Nexus utilise l'API et la clé de
  l'utilisateur lorsqu'elle est configurée ; sinon, Quark ouvre la page du mod.

## Sauvegardes

- **Un dossier central.** `save_root` remplace l'ancien historique de
  sauvegardes. Vide, il désactive Ludusavi et affiche un bandeau dans la
  bibliothèque.
- **Configuration par jeu.** Quark écrit `config.yaml` avec le préfixe Wine, le
  dossier d'installation et les exécutables du jeu.
- **Lancement enveloppé.** Chaque partie passe par `ludusavi wrap`, qui sauvegarde
  avant et après la session.
- **Secours.** Si le wrapper échoue, une sauvegarde directe est lancée en
  arrière-plan ; une notification signale un second échec.
- **Fermeture propre.** Quitter Quark laisse jusqu'à dix secondes au wrapper
  pour terminer avant de tuer le groupe du jeu.

## Thèmes et interface

- **Thèmes d'extension.** Un manifeste peut fournir jusqu'à 32 palettes avec les
  quatorze couleurs habituelles. Elles apparaissent avec un badge **Extension**.
- **Identifiant stable.** Le thème choisi est stocké sous la forme
  `ext:<extension>:<thème>` ; les anciens noms comme `catppuccin_mocha` restent
  lisibles.
- **Repli.** Si le thème sélectionné disparaît, l'interface revient au premier
  thème disponible.
- **Notes de version GitHub.** La fenêtre de mise à jour affiche le HTML publié
  par GitHub, assaini, avec titres, code, tableaux et images.
- **Finitions.** Icônes Lucide officielles, contraste des boutons, PNG
  transparents, logo redimensionnable, sous-menu de statut à droite et
  identifiant RAWG réutilisé sans nouvelle recherche.
- **Réglages de lancement sur le jeu.** Les arguments, variables
  d'environnement et choix Proton sont modifiés directement dans la fiche.

## Vérifications

- `cargo test --locked` : 424 tests verts, 5 ignorés.
- `cargo check --manifest-path quark-tauri/Cargo.toml --locked` : aucune erreur.
- `node --test ui-tests/*.test.mjs` : 51 tests verts.
- `tools/check-version.sh` confirme la version 2.4.4 partout.
