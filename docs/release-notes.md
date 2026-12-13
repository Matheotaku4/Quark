# Quark 3.1.0 — réparation, langue et DLC GOG, paquets Linux

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Réparer un jeu Epic ou GOG

La fiche d'un jeu installé propose maintenant **Réparer**. Quark vérifie les
fichiers et télécharge seulement ceux qui manquent ou qui sont corrompus, sans
tout réinstaller. La réparation passe par la file de téléchargements : elle
affiche sa progression et peut être annulée.

## Choisir la langue et les DLC GOG

Avant une installation GOG, Quark interroge gogdl et affiche :

- les langues publiées par le jeu, avec la langue de l'interface présélectionnée ;
- les DLC possédés, avec leur taille, et les boutons **Tout** et **Aucun**.

La taille estimée suit la sélection. La langue et les DLC choisis sont
enregistrés avec le jeu : une mise à jour ou une réparation reprend le même
choix.

## Paquet Debian et Flatpak

La release publie deux nouveaux formats, en plus de l'AppImage et de l'archive.

Debian et Ubuntu :

```bash
sha256sum -c quark-3.1.0-linux-x86_64.deb.sha256
sudo apt install ./quark-3.1.0-linux-x86_64.deb
```

Flatpak :

```bash
sha256sum -c quark-3.1.0-linux-x86_64.flatpak.sha256
flatpak install --user ./quark-3.1.0-linux-x86_64.flatpak
flatpak run io.github.matheotaku4.quark
```

Pour ces deux formats, la mise à jour intégrée est désactivée : utilisez
`apt` ou `flatpak update`, ou installez le nouveau paquet. L'AppImage et
l'archive continuent de se mettre à jour depuis Quark.

Le Flatpak est nouveau. Si un jeu ne démarre pas dans le bac à sable, utilisez
l'AppImage ou le `.deb` et signalez le problème.

## Mise à jour

Depuis l'AppImage ou l'archive, la mise à jour intégrée reste disponible.
Sinon, téléchargez le format de votre choix dans la release et gardez votre
configuration.
