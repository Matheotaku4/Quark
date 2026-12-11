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

- La politique de sécurité du contenu des fenêtres Tauri est stricte : aucun
  script inline, aucune ressource distante non déclarée.
- Les commandes Tauri sont limitées par une liste d'autorisation générée dans
  `quark-tauri/build.rs` et recoupée dans `quark-tauri/capabilities/default.json`.
- Les identifiants de boutiques sont écrits atomiquement avec les droits
  `0600` dans le dossier de configuration de l'utilisateur. Ils ne sont jamais
  journalisés ni envoyés à un serveur Quark.
- Un profil portable importé n'exécute jamais de commande : les scripts avant
  lancement, les wrappers et les variables d'environnement dangereuses qu'il
  contient sont ignorés, et les valeurs locales sont conservées.
- Les archives de release sont signées avec minisign ; Quark vérifie la
  signature avant d'installer une mise à jour.
- Aucune télémétrie n'est collectée.

## Périmètre

Les jeux, scripts d'extension et fichiers téléchargés depuis une boutique
s'exécutent avec les droits de l'utilisateur. Quark ne sandboxe pas les jeux :
utilise Proton, Flatpak ou un compte système dédié pour isoler un titre non
fiable.
