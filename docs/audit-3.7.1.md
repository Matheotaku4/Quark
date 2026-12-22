# Audit Quark 3.7.1 — corrections, sécurité et vérification

Date : 2026-12-22. Base : branche `main` au commit `050b8d2`, après la
publication de la 3.7.0 (`251f8d9`) et ses deux correctifs. La version 3.7.0 et
son tag ne sont pas modifiés.

## Problèmes identifiés

L'audit de la 3.7.0 laissait huit chantiers résiduels, classés **HIGH** pour les
données utilisateur et la sécurité :

| # | Gravité | Module | Problème |
| --- | --- | --- | --- |
| 1 | HIGH | `src/mods/`, `quark-tauri` | Désinstallation et mise à jour de mods peu sûres : fichiers non suivis par empreinte, originaux non restaurés, fichiers modifiés par l'utilisateur supprimés, pas de journal d'arrêt brutal, conflits partagés écrasés. |
| 2 | HIGH | `src/providers/itch.rs` | Téléchargements itch.io sans plafond réel, `Content-Length` seul, temporaires prévisibles, transfert tronqué accepté, dossier final partiel. |
| 3 | HIGH | `ludusavi.rs`, `installer.rs`, `proton_manager.rs`, `session.rs`, `tools.rs`, `update.rs`, `steamlib.rs` | Processus externes sans limite ou tuant seulement le parent, descendants bloquants, sortie non bornée. |
| 4 | HIGH | `cloud_saves.rs`, `epic_bridge.rs` | Conflits Epic dépendants d'un marqueur unique ; marqueur absent/corrompu désactivait la détection, pas de comparaison des contenus locaux et cloud, pas de marqueur d'opération en cours. |
| 5 | HIGH | `cloud_saves.rs`, `settings.js` | Instantanés sans rétention : accumulation illimitée, aucune vérification d'intégrité, pas d'espace disque affiché, pas de protection des instantanés importants. |
| 6 | MEDIUM | `ludusavi.rs` | Exports temporaires non uniques, permissions non contrôlées, écrasement d'un export existant possible. |
| 7 | HIGH | `net.rs` et clients HTTP publics | SSRF et DNS rebinding possibles : validation du nom uniquement, redirections non contrôlées, résolution multiple, plages privées incomplètes. |
| 8 | MEDIUM | configuration, UI, documentation | Pas de réglages de rétention, pas d'affichage de l'espace utilisé, documentation des limites, des mods et des instantanés à mettre à jour. |

Aucun problème **CRITICAL** n'a été trouvé dans le périmètre de cette mission.

## Corrections appliquées

### Mods

- `ModFileEntry` mémorise le chemin, le SHA-256 du fichier du mod et l'état de
  l'original (`had_original`, `original_sha256`).
- `install.rs` : planification sans écriture, sauvegardes d'originaux par mod
  dans `.quark-mods/originals/<id>/`, écritures atomiques, journal
  `.quark-mods/journal/<id>.json` et `.files`, validation par renommage en
  `.done.json`, annulation et reprise au démarrage. Un fichier fourni par un
  autre mod actif est refusé à l'installation et à la mise à jour.
- Désinstallation : suppression uniquement si le SHA-256 correspond encore,
  restauration de l'original sinon conservation du fichier modifié et copie de
  récupération dans `.quark-mods/recovery/<id>/`. Un fichier supprimé à la main
  est recréé depuis l'original s'il existait. Les liens symboliques sont
  préservés. `uninstall_modified_count` alimente une confirmation explicite.
- Manifestes 3.7.0 : reconnus comme anciens et déplacés en quarantaine sans
  supprimer ni le manifeste ni les fichiers ; les fichiers modifiés restent en
  place.
- `recover_pending_root` est appelé au démarrage des commandes de mods et avant
  toute mise à jour.

### itch.io

- Limite `MAX_ITCH_DOWNLOAD` de 20 GiB (taille annoncée par l'API, en-tête
  `Content-Length` et octets reçus).
- Comptage réel pendant le flux, refus des réponses tronquées ou annulées,
  nettoyage du `.part` en cas d'erreur, noms temporaires aléatoires exclusive
  (`create_new`), création atomique du dossier final et validation de l'URL
  finale après redirections.

### Processus externes

- `process::run_with_timeout` : groupe de processus dédié, SIGTERM puis SIGKILL
  après un délai de grâce, lecteurs de sortie bornés, statut et dépassement
  retournés dans `TimedOutput`.
- Ludusavi : 15 min pour sauvegarde et restauration, 60 s pour liste et aperçu.
- Installateur : 2 h ; SteamCMD : 30 min ; Wine/winetricks, Proton et outils
  existants conservent leurs limites avec arrêt du groupe ; vérifications de
  version et lancement Steam bornés.

### Sauvegardes Epic

- Le marqueur contient l'horodatage local, le manifeste cloud et l'empreinte
  du contenu local, ainsi qu'un drapeau `pending`. Un marqueur corrompu ou
  illisible est distingué d'un marqueur absent.
- Chaque synchro commence par un aperçu ; `latest_cloud_manifest` récupère le
  manifeste cloud et `local_manifest` calcule l'empreinte des fichiers locaux.
  Une divergence des deux côtés, une suppression, une opération en attente ou
  un marqueur manquant avec contenu différent bloque l'écrasement silencieux
  et demande une résolution. Le marqueur n'est validé qu'après succès.

### Instantanés

- Métadonnées `.meta/<id>.json` avec horodatage, raison, protection, nombre de
  fichiers, taille et empreinte SHA-256 de l'arbre.
- `SaveSnapshot` expose `verified` et `protected` ; l'interface affiche
  l'espace total utilisé et signale les instantanés protégés ou non vérifiés.
- Rétention configurable (`snapshot_keep` 1–500, défaut 20 ;
  `snapshot_max_age_days` 0–3650, défaut 30). La purge garde toujours le
  dernier instantané vérifié, ignore les instantanés protégés (avant
  restauration et importés), les instantanés altérés et les anciens sans
  métadonnées. Elle utilise un plan `.retention-plan.json`, renomme les
  dossiers vers `.trash-*`, valide par `.retention-done.json` puis supprime ;
  toute erreur avant validation remet les dossiers en place et un redémarrage
  termine ou annule proprement.

### Ludusavi

- Temporaires `create_unique_temp` : nom aléatoire (ring), création exclusive
  `O_EXCL`, mode `0600`. Publication sans écrasement via `hard_link` et
  suffixes numérotés ; nettoyage du temporaire en cas d'échec.

### Réseau

- `PublicResolver` implémente `reqwest::dns::Resolve` : la résolution est
  contrôlée avant connexion et toute adresse privée, locale, lien-local,
  multicast, documentation, non spécifiée ou malformée est refusée, y compris
  les IPv4 mappées en IPv6 et les réponses mélangeant public et privé.
- Politique de redirection personnalisée appliquant les mêmes règles et HTTPS ;
  port zéro, identifiants dans l'URL et schémas autres que HTTPS refusés.
- Clients publics utilisés par les couvertures, mods, recherche de jeux,
  extensions, recomp, Proton et comptes Epic. Les services locaux volontaires
  de Quark ne passent pas par ce client.

## Deuxième passe après audit indépendant

Un audit indépendant a relevé des chemins non couverts par les premiers tests.
Ils ont été corrigés avant publication :

- mise à jour d'un mod actif refusée si le fichier en place ne correspond plus
  à l'empreinte du manifeste (au lieu de l'écraser), et ancien manifeste sans
  empreinte refusé si le fichier existe ;
- réactivation refusée si un fichier a été modifié pendant la désactivation,
  avec recréation de la sauvegarde de l'original lorsqu'il est intact ;
- fichier désactivé modifié copié dans `.quark-mods/recovery/` avant la
  désinstallation, et dossier de désactivation laissé en place si la copie
  échoue ;
- vérification des ancêtres symboliques à la désinstallation et lors du retrait
  des anciens fichiers d'une mise à jour ;
- instantané source exclu de la purge pendant une restauration, copié dans le
  dossier de préparation avant l'instantané de sécurité, et refusé si ses
  métadonnées existent mais que son intégrité échoue ;
- plan de rétention illisible : aucune corbeille n'est supprimée et le
  nettoyage des corbeilles orphelines est suspendu ;
- erreurs d'écriture des marqueurs Epic propagées (marqueur « en cours » et
  marqueur final) ;
- arrêt du groupe résiduel d'un script avant lancement après expiration, garde
  `pid <= 0` dans `terminate_group`, plage `0.0.0.0/8` refusée et repli du
  client public sans redirections (jamais fail-open).

Des tests dédiés couvrent chacun de ces cas.

## Tests

- Rust : 673 tests unitaires passés (5 ignorés), 2 tests `critical_flows` et
  6 tests `gog_cloud_e2e` (dont 6/6 avec le vrai binaire gogdl), 0 échec ;
  détails et résultats dans `docs/verification/3.7.1/README.md`.
- Tauri : 48 tests unitaires et 1 test de sécurité, 0 échec.
- JavaScript : 129 tests passés, 0 échec (dont les tests 3.7.1 de réglages,
  instantanés, confirmation des mods et notes de version).
- Scénarios de résistance couverts : arrêt brutal de l'installation,
  désinstallation, purge et synchro ; temporaires concurrents ; fichiers
  corrompus ; réponses tronquées ou trop grandes ; processus bloquant SIGTERM ;
  redirections et résolutions mixtes ; permissions refusées ; chemins Unicode,
  liens symboliques et traversée de chemin.
- Non exécutés : autres distributions Linux, matériel SteamOS/Deck, sessions
  Wayland/X11 réelles, vrais comptes Epic/GOG/itch.io, réseau réellement
  instable ou disque plein physique.

## Risques restants et limites

- Les tests réseau utilisent des résolutions et URL simulées ; aucun test
  n'utilise un vrai serveur DNS malveillant ni une requête réelle via le
  résolveur public (le filtrage est testé directement, et le client public
  n'est jamais construit sans contrôle des redirections).
- Le plafond itch.io de 20 GiB n'est pas réglable dans l'interface.
- La rétention ne s'applique qu'aux instantanés locaux de conflits cloud, pas
  aux sauvegardes Ludusavi du dossier central.
- L'import d'instantanés est protégé de la purge automatique ; une accumulation
  d'imports reste possible et relève de l'utilisateur.
- Les conflits de mods sont refusés à l'installation ; les modifications faites
  hors Quark sont conservées mais ne peuvent pas être fusionnées
  automatiquement.
- Les tests et builds ont été réalisés dans un conteneur Linux x86_64
  (Ubuntu 24.04.5) ; voir la fiche de vérification pour l'environnement exact.
