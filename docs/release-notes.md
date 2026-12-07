# Quark 2.4.1 — interface multilingue et erreurs traduites

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **Les Réglages et la Boutique parlent enfin les six langues.** Les libellés
  qui n'existaient qu'en français et en anglais sont traduits en espagnol,
  allemand, portugais et russe. Les compteurs dynamiques (mods installés,
  portages, recommandations) passent eux aussi par le catalogue i18n.
- **Les erreurs du backend sont traduites.** Jeu ou dossier introuvable,
  réglage invalide, échec de sauvegarde ou d'installation, messages de boutique
  et de Thunderstore : les cas courants s'affichent dans la langue de
  l'interface, avec repli sur le message d'origine.
- **Quitter demande confirmation.** `Ctrl+Q`, le menu Deck et la zone de
  notification préviennent lorsqu'une partie ou une installation tourne, au
  lieu de tout arrêter sans accord.
- **Caches de shaders Mesa et OpenGL.** Les lancements Proton pointent aussi
  `MESA_SHADER_CACHE_DIR` et `__GL_SHADER_DISK_CACHE_PATH` vers le cache géré
  par Quark.
- **Identifiants Steam vérifiés.** La clé Web API et le SteamID64 sont validés
  ensemble avant enregistrement, et les secrets restent dans
  `credentials.json` (0600).
- **Recherche de boutique plus précise.** Le filtre de « Mes jeux » cherche
  dans le fournisseur et l'identifiant produit, plus dans le chemin
  d'installation.

## Corrections et robustesse

- **Réglages refusés.** Un réglage invalide ne laisse plus la valeur fautive à
  l'écran : la configuration est rechargée et l'erreur est signalée.
- **Transferts de boutique.** Les boutons Synchroniser et Installer l'outil
  affichent de nouveau leur progression, puis rafraîchissent les comptes.
- **Installations périmées.** Un état « installation en cours » sans tâche
  vivante est présenté comme échec au lieu de bloquer la fiche.
- **Préfixe Wine jamais créé.** Il n'est plus signalé comme incomplet.
- **Métadonnées.** La recherche IGDB/RAWG privilégie une égalité de titre et
  lit les sociétés `involved_companies` pour le développeur.

## Vérifications

- `cargo test --locked` : 431 tests verts, 5 ignorés.
- `cargo clippy --all-targets --locked -- -D warnings` : aucune sortie.
- `cargo fmt --all --check` : aucune sortie.
- `node --test ui-tests/*.test.mjs` : 26 tests verts.
- `tools/check-version.sh` confirme la version 2.4.1 partout.
- Le crate `quark-tauri` est compilé et testé par le CI de release (GTK/WebKit
  ne sont pas installés dans l'environnement de rédaction).
