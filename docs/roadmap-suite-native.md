# La suite de la refonte native

Ce document décrit ce que je veux faire ensuite pour Quark, une fois la version
native (`quark/`, devenue la version principale et unique sous le nom `quark`). Il sert de cap : chaque chantier y est décrit avec son objectif,
son périmètre de première version, ce qui est explicitement hors périmètre,
les pistes techniques et les critères qui permettront de dire « c'est fait ».

Principes qui s'appliquent à tous les chantiers :

- La logique métier va dans le cœur (`src/`), l'interface native ne fait que
  la piloter, comme aujourd'hui.
- Aucune télémétrie, aucun envoi de données sans opt-in explicite et aperçu
  de ce qui part.
- Le format de configuration et les emplacements de données restent
  compatibles ; toute nouveauté de format est additive et tolérée par les
  anciennes versions.
- Chaque chantier arrive avec ses tests et ses chaînes dans les six langues.

## 1. Collections intelligentes et coach backlog

Retiré en 4.2.0 : les collections à règles et le coach backlog livrés en 4.1.0
ont été supprimés (interface, cœur et traductions). Le champ `collections`
d'une configuration ou d'un profil 4.1 reste toléré à la lecture et ignoré.

## 2. Crash Doctor

### Objectif

Quand un jeu Proton/Wine plante, ne pas laisser l'utilisateur devant un
log illisible : expliquer ce qui s'est probablement passé et proposer un
correctif concret, réversible, en un clic quand c'est sûr.

### Périmètre

- Capture automatique du log de session et du code de sortie quand un jeu se
  termine anormalement ou trop vite.
- Analyse locale par motifs connus : DLL manquante, runtime absent
  (vcrun, dotnet, physx), erreur Vulkan/DXVK/VKD3D, anti-triche,
  Media Foundation, chemin ou permission, préfixe corrompu.
- Diagnostic en langage clair, avec le niveau de confiance et l'extrait de
  log qui justifie la conclusion.
- Correctifs proposés, toujours confirmés par l'utilisateur : installer un
  composant winetricks, ajouter un override DLL, changer de version Proton,
  ajuster une variable d'environnement, réparer ou recréer le préfixe
  (avec sauvegarde préalable).
- Historique des crashs par jeu, pour voir si un correctif a réellement
  aidé.
- Base de recettes locale versionnée dans le dépôt ; contribution
  communautaire possible plus tard, uniquement en opt-in, avec anonymisation
  et aperçu exact de ce qui serait partagé.

### Hors périmètre

- Aucun envoi automatique de logs.
- Aucune modification silencieuse du préfixe ou des réglages du jeu.

### Critères d'acceptation

- Un crash simulé par DLL manquante produit un diagnostic correct et le bon
  correctif.
- Chaque correctif peut être annulé ou laisse une trace permettant de
  revenir en arrière.
- Le diagnostic fonctionne hors ligne.

### État dans la 4.2.0

Livré : capture automatique du journal de session et du code de sortie quand une
session non arrêtée par l'utilisateur se termine anormalement (code non nul,
signal) ou trop vite (moins de 60 s) ; analyse locale hors ligne par 13 recettes
et un cas inconnu (`src/crash_recipes.json` versionné) couvrant DLL manquante,
vcrun, dotnet, physx, Media Foundation, Vulkan, DXVK, VKD3D, anti-triche,
préfixe corrompu, disque plein, permissions et chemin ; diagnostic en langage
clair avec niveau de confiance, extrait du journal et numéro de ligne ;
correctifs toujours confirmés (verbes Winetricks, override de DLL, changement de
runtime Proton, variable d'environnement, réparation du registre du préfixe,
recréation du préfixe avec sauvegarde), annulables et suivis par jeu (aidé,
n'a pas suffi, annulé) ; modale Crash Doctor, onglet Réglages → Crash et bouton
depuis l'onglet Journal.

Reste hors 4.2.0 : contribution communautaire de recettes (opt-in,
anonymisation et aperçu).

## 3. Overlay natif en jeu (sans replay)

### Objectif

Un overlay Quark pendant la partie, léger et natif, qui remplace les
allers-retours vers le bureau. Explicitement **sans** fonction replay ni
capture vidéo : les captures d'écran existantes restent le périmètre média.

### Périmètre

- Raccourci configurable pour ouvrir/fermer l'overlay, compatible X11 et
  Wayland dans la limite des protocoles (portail raccourcis globaux quand
  il est disponible).
- Panneaux : FPS et frametime (en s'appuyant sur MangoHud quand il est là),
  temps de session, batterie et température sur Deck, succès récents,
  notes du jeu, capture d'écran, retour à Quark, quitter le jeu proprement.
- Rendu par le moteur natif existant, budget mémoire strict, aucun impact
  mesurable sur les FPS quand l'overlay est fermé.
- Navigation manette complète, pensée pour le mode Deck et Big Picture.
- Réglages par jeu : activer ou non, position, opacité, panneaux affichés.

### Hors périmètre

- Pas de replay, pas d'enregistrement vidéo, pas de diffusion en direct.
- Pas de navigateur web intégré.
- Pas d'injection dans le processus du jeu : si une technique l'exige, elle
  est écartée.

### Critères d'acceptation

- Ouverture et fermeture sans perte de focus définitive pour le jeu.
- Aucun surcoût FPS mesurable overlay fermé, surcoût borné overlay ouvert.
- Fonctionne en mode Deck à la manette, sans clavier ni souris.

## 4. Gestion du stockage

### Objectif

Savoir ce qui prend de la place, récupérer de l'espace sans casser les
jeux, et déplacer une bibliothèque sans tout réinstaller.

### Périmètre

- Vue d'ensemble par disque : jeux, préfixes Wine, shader caches,
  sauvegardes, outils gérés, captures, avec treemap ou barres proportionnelles.
- Détail par jeu : taille d'installation, préfixe, shaders, sauvegardes,
  dernière session, pour décider quoi garder.
- Actions sûres et confirmées : vider un shader cache, supprimer un préfixe
  orphelin, archiver un jeu peu joué, désinstaller en gardant les
  sauvegardes.
- Déplacement d'un jeu entre disques ou dossiers, avec mise à jour des
  chemins et vérification d'intégrité après copie.
- Compression Btrfs (zstd) proposée quand le système de fichiers le permet,
  avec gain estimé avant/après.
- Suggestions : jeux non lancés depuis longtemps et volumineux, doublons
  entre stores, préfixes sans jeu correspondant.
- Alertes douces quand un disque passe sous un seuil libre configurable,
  notamment avant un gros téléchargement.

### Hors périmètre

- Aucune suppression automatique sans confirmation explicite.
- Pas de nettoyage hors des dossiers gérés par Quark, sauf chemins connus et
  affichés avant action.

### Critères d'acceptation

- Les tailles affichées correspondent à l'occupation réelle à quelques
  pourcents près.
- Un déplacement de jeu suivi d'un lancement fonctionne sans réinstallation.
- Chaque action destructive montre exactement ce qui va être supprimé.

### État dans la 4.2.0

Livré : vue par disque lue dans `/proc/mounts` avec barre empilée et barres par
catégorie (jeux, préfixes, shaders, sauvegardes, outils, captures, données
Quark) ; détail par jeu (installation, préfixe, shaders, sauvegardes, dernière
session) ; actions sûres confirmées (vider les shaders, supprimer un préfixe
orphelin, archiver en `.tar.gz` vérifiée avec index et restaurer, désinstaller
en gardant préfixe et sauvegardes, déplacer avec copie vérifiée octet par octet
puis mise à jour des chemins ; les jeux Steam ne sont pas déplacés) ;
compression Btrfs zstd avec gain estimé avant et espace libéré mesuré après ;
suggestions (gros jeux non lancés depuis 180 jours, doublons entre boutiques,
préfixes orphelins, archives) ; alerte douce par disque avec seuil libre
configurable (10 Go par défaut, 0 = désactivé) et avertissement avant un
téléchargement vers un disque sous le seuil.

Reste hors 4.2.0 : aucune suppression automatique, aucun nettoyage hors des
dossiers gérés par Quark ou des chemins connus affichés avant action.

En 4.3.0 : l'onglet Disque vit dans `quark/src/views/storage.rs` et regroupe
la vue par disque et l'entretien dans une seule carte Stockage ; aucune action
n'a été retirée.

## 5. Intégration Sunshine

### Objectif

Jouer à sa bibliothèque Quark sur la TV, le téléphone ou un autre PC du
réseau local, via Sunshine (hôte) et Moonlight (client), sans quitter
l'écosystème Quark.

### Périmètre

- Détection de Sunshine installé, état du service, aide à l'installation et
  à l'appairage Moonlight depuis les réglages de Quark.
- Exposition des jeux Quark comme applications Sunshine : chaque jeu choisi
  devient lançable depuis Moonlight, avec jaquette quand le format le permet.
- Lancement orchestré par Quark : réglages Proton, overlay et captures
  restent cohérents, la session est comptée dans le temps de jeu.
- Profils de streaming par appareil : résolution, FPS, HDR, débit conseillé,
  Wake-on-LAN pour réveiller la machine.
- Arrêt propre de la session depuis Quark ou depuis le client, retour à
  l'état précédent (résolution, écran) après la session.
- Avertissements clairs : réseau local recommandé, latence, exposition hors
  du réseau local déconseillée sans VPN.

### Hors périmètre

- Quark ne réimplémente pas un serveur de streaming : Sunshine reste le
  moteur, Quark l'intègre.
- Pas de relais cloud ni de compte tiers.

### Critères d'acceptation

- Depuis Moonlight sur le même réseau, lancer un jeu Quark, jouer, quitter,
  et retrouver la session dans les statistiques.
- Aucune modification durable de la configuration Sunshine sans aperçu et
  sauvegarde de l'existant.

## 6. Plugins WASM

### Objectif

Permettre d'étendre Quark sans forker : sources de métadonnées, actions sur
la bibliothèque, intégrations, dans un bac à sable strict.

### Périmètre

- Runtime WebAssembly embarqué, plugins en `.wasm` avec manifeste déclarant
  nom, version, auteur et permissions demandées.
- Permissions explicites et révocables : lire la bibliothèque, proposer des
  métadonnées, accès réseau à des domaines déclarés, écrire dans un dossier
  propre au plugin. Rien d'autre par défaut.
- API versionnée et documentée : points d'extension pour les métadonnées,
  les actions de fiche de jeu, les sources de recherche, les notifications.
- Installation depuis un fichier local ou une URL HTTPS, vérification de
  signature ou d'empreinte, mise à jour contrôlée par l'utilisateur.
- Isolation : limites CPU et mémoire, timeout, un plugin qui plante ne
  plante pas Quark, journal par plugin.
- Exemples officiels dans le dépôt pour servir de modèle, dont la migration
  des extensions de recherche actuelles vers ce format si c'est pertinent.

### Hors périmètre

- Pas d'accès direct au système de fichiers de l'utilisateur ni aux
  identifiants des stores.
- Pas de marketplace centralisée au départ : installation par fichier ou
  URL, catalogue communautaire éventuel plus tard.

### Critères d'acceptation

- Un plugin d'exemple s'installe, demande ses permissions, fonctionne, se
  désactive et se supprime proprement.
- Un plugin hostile de test ne peut ni lire hors de son dossier, ni bloquer
  l'interface, ni contacter un domaine non déclaré.

## 7. Galerie de thèmes et éditeur visuel

### Objectif

Passer des thèmes intégrés et des variables CSS limitées à un vrai système
de thèmes partageables, créables sans écrire de code.

### Périmètre

- Format de thème documenté et versionné : couleurs, coins, espacements,
  typographie, arrière-plans, icônes quand c'est possible, métadonnées
  (nom, auteur, licence, aperçu).
- Galerie intégrée : thèmes fournis, thèmes installés, import/export en un
  fichier, aperçu avant application, retour au thème précédent en un clic.
- Éditeur visuel dans Quark : choisir les couleurs au sélecteur, ajuster
  les rayons et densités, voir le résultat en direct sur de vrais écrans,
  contrôles de contraste et d'accessibilité intégrés.
- Compatibilité : les anciens réglages de couleurs personnalisées sont
  convertis en thème utilisateur, rien n'est perdu.
- Partage simple : exporter son thème, l'importer chez quelqu'un d'autre,
  sans compte ni serveur obligatoire ; catalogue communautaire éventuel
  plus tard, avec modération.

### Hors périmètre

- Pas de CSS arbitraire ni de code dans les thèmes : un thème est déclaratif
  et sûr à partager.
- Pas de thèmes payants ni de boutique.

### Critères d'acceptation

- Créer un thème dans l'éditeur, l'exporter, le réimporter sur une autre
  installation et obtenir le même rendu.
- Un thème illisible déclenche un avertissement de contraste avant
  application.
- Aucun thème ne peut dégrader les performances de rendu de façon mesurable.

### État dans la 4.3.0

Première étape livrée : format de thème v1 (`src/config/theme.rs`), galerie à
aperçu réel, éditeur visuel avec contraste WCAG, jusqu'à 64 thèmes
personnalisés dans `config.json`, mots-clés de recherche, tests et captures
(`settings-themes`, `theme-editor`). Restent à faire : export/import JSON,
export CSS et conversion du CSS existant, retour au thème précédent,
sélecteur de couleur visuel, et passe complète sur les thèmes clairs.

## Ordre de réalisation suggéré

1. **Gestion du stockage** : livré en 4.2.0.
2. **Crash Doctor** : livré en 4.2.0.
3. **Collections intelligentes et coach backlog** : retiré en 4.2.0.
4. **Galerie de thèmes et éditeur visuel** : première étape livrée en 4.3.0
   (format v1, galerie, éditeur visuel) ; export/import, confort et thèmes
   clairs restent à faire.
5. **Overlay natif** : gros morceau technique, à faire quand la native est
   stabilisée comme version principale.
6. **Intégration Sunshine** : dépend de l'overlay et des profils d'affichage
   pour être vraiment confortable.
7. **Plugins WASM** : chantier de plateforme, à cadrer tôt (API, permissions)
   mais à livrer quand les points d'extension sont stabilisés par les
   chantiers précédents.
