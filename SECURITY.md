# Sécurité

## Versions prises en charge

Les correctifs de sécurité sont publiés sur la dernière version stable de Quark.
Les versions antérieures ne reçoivent plus de mise à jour.

## Signaler une vulnérabilité

N'ouvre pas d'issue publique. Utilise
[GitHub Security Advisories](https://github.com/Matheotaku4/Quark/security/advisories/new)
pour envoyer un rapport privé. Indique la version, la distribution, les étapes
de reproduction et l'impact estimé. Une réponse arrive sous sept jours ouvrés.

## Mesures en place

- L'interface native n'embarque ni webview, ni moteur HTML, ni script tiers :
  elle dessine elle-même sa fenêtre Wayland (`xdg-shell`, `wl_shm`) ou X11 et
  ses widgets. Aucun contenu distant n'est exécuté.
- Le code `unsafe` est inventorié dans `docs/unsafe-audit.md` : boucle
  d'événements (`poll`, `eventfd`), FFI `libxkbcommon` chargée à l'exécution,
  tampons partagés Wayland `wl_shm` et X11 MIT-SHM, accélération AVX2 du rendu,
  GStreamer chargé par `dlopen`, ioctls evdev et presse-papiers/glisser-déposer
  Wayland. Chaque bloc est justifié par une opération système bornée.
- Les identifiants de boutiques sont écrits atomiquement avec les droits
  `0600` dans le dossier de configuration de l'utilisateur. Ils ne sont jamais
  journalisés ni envoyés à un serveur Quark.
- Un profil portable importé n'exécute jamais de commande : les scripts avant
  lancement, les wrappers et les variables d'environnement dangereuses qu'il
  contient sont ignorés, et les valeurs locales sont conservées.
- Le vérificateur de mises à jour du cœur contrôle les signatures minisign
  avant d'installer une archive.
- Aucune télémétrie n'est collectée.

## Périmètre

Les jeux, scripts d'extension et fichiers téléchargés depuis une boutique
s'exécutent avec les droits de l'utilisateur. Quark ne sandboxe pas les jeux :
utilise Proton, Flatpak ou un compte système dédié pour isoler un titre non
fiable.
