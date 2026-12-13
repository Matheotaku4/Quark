# Quark 3.0.2 — téléchargements GOG réparés et désinstallation immédiate

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Téléchargements GOG

Quark n'affiche plus « gogdl a terminé sans dossier d'installation complet »
après un téléchargement GOG réussi. gogdl laisse un dossier
`.gogdl-download-cache` dans le jeu installé ; Quark le prenait pour une reprise
interrompue et refusait l'installation. Ce dossier n'est plus un marqueur de
reprise : seuls `.gogdl-resume` et les fichiers `.info.download` en sont.

Quark retrouve aussi un jeu installé dans un sous-dossier imbriqué, par exemple
`Pack/Jeu`, même quand d'autres jeux sont déjà dans le dossier de destination.

## Désinstallation

La fiche du jeu disparaît de la bibliothèque dès la fin de la désinstallation.
La sélection, les jeux marqués et la bibliothèque sont mis à jour tout de suite,
sans redémarrer le launcher.

## Mise à jour

Les mises à jour automatiques restent disponibles. Sinon, téléchargez
l'AppImage ou l'archive de la release, remplacez l'ancien fichier et gardez
votre configuration.
