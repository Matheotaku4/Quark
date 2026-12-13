# Quark 3.0.1 — téléchargements en direct et installations GOG réparées

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Téléchargements

La file a maintenant sa propre page, à droite de **Bibliothèque**. Vous y voyez
chaque jeu, son état, sa priorité, sa vitesse et son pourcentage. La progression
suit les événements du backend en direct : plus besoin de fermer et rouvrir la
fenêtre. La barre du haut garde une seule icône, celle des mises à jour.

## Réglages d'un jeu

Les onglets **Images** et **Réglages globaux** sont retirés de la fiche de jeu.
Ces deux menus restent disponibles séparément et reprennent le même thème :
même disposition à deux colonnes, mêmes cartes et mêmes icônes que les réglages
du jeu.

## GOG

gogdl 1.x ne crée pas le fichier `goggame-<id>.info`. Quark accepte maintenant
le dossier créé après une sortie réussie, puis écrit le manifeste manquant pour
les mises à jour et la détection d'une installation existante. La taille
annoncée avant l'installation prend `install_size`, sinon la plus grande valeur
du bloc `size`. Quark n'additionne plus les dépôts universel et anglais ; les
valeurs de quelques octets ne sont plus affichées.

## Désinstallation Epic

La désinstallation supprime le dossier **et** la fiche du jeu dans la
bibliothèque Quark.

## Mise à jour

Les mises à jour automatiques restent disponibles. Sinon, téléchargez
l'AppImage ou l'archive de la release, remplacez l'ancien fichier et gardez
votre configuration.
