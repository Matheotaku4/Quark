# Quark 2.2.8 — fiches Steam et bibliothèque qui suit le disque

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Nouveautés

- **Fiche Steam à l'ajout.** Quand vous ajoutez un jeu, Quark cherche les fiches
  Steam qui portent le même nom. Vous choisissez la bonne, et elle remplit
  l'AppID, l'éditeur, la date de sortie, les genres, la description et les
  illustrations manquantes. La même recherche est disponible dans
  **Réglages du jeu → Données → Chercher sur Steam**.
- **Import Steam automatique.** Une synchronisation Steam ajoute désormais les
  jeux repérés sans passer par une liste à cocher : une barre de progression
  suit l'import, puis les métadonnées se complètent en arrière-plan.
- **Illustrations automatiques.** Un jeu ajouté récupère sa jaquette, son
  bandeau, son logo et son icône en arrière-plan, sans ouvrir de fenêtre.
- **Retrait avec le dossier.** La fenêtre de retrait propose de supprimer aussi
  le dossier d'installation, décoché par défaut. Les dossiers système, le
  dossier personnel et les liens symboliques sont refusés.

## Changements

- Les valeurs par défaut des jeux ne s'appliquent plus aux jeux existants :
  elles sont copiées à l'ajout. Le bouton **Défaut** des réglages d'un jeu reste
  le moyen explicite de recopier un défaut.
- Une installation de boutique absente du disque est marquée désinstallée au
  démarrage et après une synchronisation, au lieu de rester « installée ».
- La liste des jeux n'affiche plus la pastille de statut, déjà présente dans la
  fiche ; le statut se change par le clic droit.
- La fiche d'un jeu perd le menu de statut et le bouton **Sites** : la recherche
  de sites reste dans la palette de commandes.
- La comparaison des succès entre boutiques est retirée ; les succès d'un jeu
  restent triés du plus courant au plus rare.
- Les images d'illustration ne sont proposées que si le serveur les sert
  encore : plus d'aperçu cassé dans le choix des visuels.
- **Choisir une image** répond en une seconde environ : les sondes d'images
  partent en parallèle, s'arrêtent au bout de trois secondes et la liste est
  gardée cinq minutes.

## Corrections

- Une installation GOG terminée n'est plus déclarée incomplète quand un
  exécutable secondaire du manifeste manque (DLC ignorés, variante de langue,
  lanceur). Quark garde le dossier, l'enregistre et signale dans une notice
  l'exécutable absent.
- **Désinstaller** ne bloque plus sur « dossier d'installation introuvable » :
  le dossier est retrouvé par son manifeste, et s'il a déjà disparu, seul
  l'enregistrement est nettoyé. Un jeu installé directement dans la racine
  choisie peut être supprimé, sauf si d'autres jeux partagent cette racine.

## Vérifications

- `cargo test --workspace --locked` : 367 tests.
- `cargo fmt --all --check` et `node --test ui-tests/` passent.
- La couche Tauri n'est pas compilée dans l'environnement de rédaction (pas de
  GTK ni de WebKit) : `cargo check -p quark-tauri` reste à faire sur une machine
  de bureau avant publication.
