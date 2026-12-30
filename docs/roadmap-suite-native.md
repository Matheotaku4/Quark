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

### Objectif

Aider à choisir quoi jouer dans une bibliothèque qui grandit, au lieu de
faire défiler une liste. Deux volets : des collections définies par des
règles, et un coach qui propose un jeu selon le contexte du moment.

### Collections intelligentes

- Une collection est un ensemble de règles combinables (ET/OU) : store,
  statut, favori, tags, genre, durée HowLongToBeat, note ProtonDB, temps de
  jeu, dernière session, installé ou non, succès débloqués.
- Exemples fournis : « Petits jeux du soir » (moins de 10 h, installé),
  « Pépites Linux » (ProtonDB Gold ou mieux), « Oubliés » (pas lancé depuis
  6 mois), « Presque finis » (succès au-delà de 80 %).
- Éditeur de règles visuel dans l'interface native, aperçu en direct du
  nombre de jeux correspondants, épinglage dans la barre latérale.
- Les règles sont stockées dans la configuration ; l'évaluation est locale,
  instantanée et sans réseau.

### Coach backlog

- Entrées simples : temps disponible (30 min, 1 h, soirée), humeur
  (détente, défi, histoire, multijoueur), envie de nouveauté ou de reprise.
- Proposition d'un jeu, avec les raisons affichées (« installé, 6 h pour le
  finir, pas touché depuis mars »), bouton « un autre » et roulette
  pondérée pour les indécis.
- Objectifs doux optionnels : finir un jeu du backlog par mois, série de
  sessions, sans mécanique punitive ni notifications agressives.
- Statistiques associées : valeur du backlog, coût par heure jouée, date
  estimée de fin du backlog au rythme actuel.

### Hors périmètre

- Aucune recommandation basée sur un service externe ou un compte tiers.
- Pas de classement social ni de comparaison entre utilisateurs.

### Critères d'acceptation

- Créer, modifier, supprimer et épingler une collection sans redémarrer.
- Le coach propose un jeu installé en moins d'une seconde, raisons incluses.
- Les règles survivent à un redémarrage et à un export/import de profil.

### État dans la 4.1.0

Livré : collections à règles (boutique, statut, favori, tag, genre, installé,
temps de jeu min/max, pas lancé depuis N jours, jamais lancé), combinaison
ET/OU, quatre modèles (backlog installé, oubliés, favoris installés,
terminés), éditeur avec aperçu en direct, épinglage et puces de filtre dans
la bibliothèque (liste et grille), suppression confirmée, stockage dans
`config.json` et export/import de profil ; coach backlog (temps, humeur,
envie de nouveauté ou de reprise), raisons détaillées, bouton « un autre »
qui écarte le jeu affiché tant qu'un autre jeu est éligible, compteurs
backlog/installés et statistiques de base, évaluation locale. Le budget de
temps compare la durée moyenne des dernières sessions ; sans historique, il
ne pénalise aucun jeu.

Reste hors 4.1.0 : règles fondées sur HowLongToBeat, ProtonDB ou les succès
(données réseau ou non stockées localement), objectifs doux (finir un jeu par
mois, séries), statistiques de valeur/coût par heure/date estimée de fin, et
roulette pondérée distincte du bouton « un autre ».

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

## Ordre de réalisation suggéré

1. **Collections intelligentes et coach backlog** : visible, différenciant,
   risque faible, tout est local.
2. **Gestion du stockage** : utile au quotidien, surtout sur Deck, et
   prépare les gros téléchargements.
3. **Crash Doctor** : là où les utilisateurs Linux souffrent le plus ;
   commencer par les motifs de crash les plus fréquents.
4. **Galerie de thèmes et éditeur visuel** : prolonge l'identité native et
   remplace proprement le CSS limité actuel.
5. **Overlay natif** : gros morceau technique, à faire quand la native est
   stabilisée comme version principale.
6. **Intégration Sunshine** : dépend de l'overlay et des profils d'affichage
   pour être vraiment confortable.
7. **Plugins WASM** : chantier de plateforme, à cadrer tôt (API, permissions)
   mais à livrer quand les points d'extension sont stabilisés par les
   chantiers précédents.
