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

## 1. Overlay natif en jeu (sans replay)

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

## 2. Intégration Sunshine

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

## 3. Plugins WASM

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

## 4. Galerie de thèmes et éditeur visuel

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
(`settings-themes`, `theme-editor`). Export/import JSON et export CSS livrés
ensuite dans la galerie (4.3.2). Restent à faire : conversion du CSS existant,
retour au thème précédent, sélecteur de couleur visuel, et passe complète sur
les thèmes clairs.

## 5. Support complet RecompLauncher et Quiver

### Objectif

Faire des ports natifs et recompilations une bibliothèque de premier rang
dans Quark, au même niveau que les jeux des boutiques : découvrir, installer,
mettre à jour, lancer et entretenir un port sans quitter Quark, en couvrant
les catalogues RecompLauncher **et** Quiver.

### Déjà présent, à ne pas refaire

- Catalogue public RecompLauncher téléchargé et mis en cache localement,
  avec fiche compacte pour éviter de recharger le gros JSON à chaque visite.
- Onglet Recomp dans la boutique : recherche, filtre Linux, actualisation.
- Installation des versions Linux depuis les releases GitHub du projet, avec
  vérification SHA-256 quand l'empreinte est publiée.
- Ajout automatique du port installé à la bibliothèque, avec métadonnées du
  catalogue et valeurs par défaut de lancement.

### Périmètre restant

- Catalogue Quiver intégré au même niveau que RecompLauncher, avec cache,
  recherche et filtres par plateforme d'origine, statut du projet et
  disponibilité Linux.
- Vue unifiée des deux catalogues : dédoublonnage quand un même port existe
  des deux côtés, source affichée, choix de la source à l'installation.
- Cycle de vie complet : détection des mises à jour, mise à jour en un clic
  avec sauvegarde de l'ancienne version et retour arrière, réparation,
  désinstallation propre en gardant sauvegardes et réglages.
- Import des installations existantes de RecompLauncher et Quiver :
  retrouver les ports déjà installés, leurs réglages et leur temps de jeu,
  sans déplacer les fichiers.
- Fichiers d'origine : quand un port exige une copie du jeu original,
  guider la sélection du fichier, vérifier son empreinte contre les sommes
  publiées, et expliquer clairement ce qui manque. Quark ne télécharge
  jamais de ROM ni de fichier protégé.
- « Prêt dans votre bibliothèque » : signaler les ports correspondant à des
  jeux déjà possédés ou présents dans la bibliothèque.
- Fiche complète : illustrations, description, auteur, licence, besoins,
  notes de version, lien du projet, état d'installation et version.
- Lancement natif propre : pas de Proton forcé sur un binaire Linux,
  réglages par jeu habituels, sauvegardes Ludusavi quand le port s'y prête,
  temps de jeu compté comme les autres jeux.
- Fonctionnement hors ligne à partir du cache, avec date de fraîcheur du
  catalogue affichée.

### Hors périmètre

- Aucun téléchargement de ROM, de BIOS ou de fichier de jeu protégé.
- Pas d'émulation : ce chantier couvre les ports et recompilations natifs,
  pas les émulateurs.

### Critères d'acceptation

- Chercher un port présent seulement dans Quiver, l'installer, le lancer
  depuis la bibliothèque, puis le mettre à jour quand une version paraît.
- Un port présent dans les deux catalogues n'apparaît qu'une fois, avec le
  choix de la source.
- Importer une installation RecompLauncher existante sans la déplacer et
  retrouver son temps de jeu.
- Un fichier d'origine incorrect est refusé avec l'empreinte attendue et
  celle du fichier fourni.

## 6. Frame generation

### Objectif

Proposer la génération d'images intermédiaires par jeu, en un réglage, pour
les jeux limités par le GPU ou plafonnés en FPS, sans dégrader la sobriété
de Quark quand la fonction est éteinte.

### Périmètre

- Moteurs Linux pris en charge : MAKO FG (gratuit, téléchargé et vérifié par
  Quark à la première sélection), LSFG-VK avec la copie Lossless Scaling de
  l'utilisateur, AFMF sur cartes AMD compatibles, NVIDIA Smooth Motion sur
  GeForce RTX compatibles. Chaque moteur n'est proposé que si le matériel et
  le pilote le permettent, avec la raison affichée sinon.
- Réglage par jeu et valeur par défaut globale : moteur, multiplicateur
  (2×, 3×, 4× quand le moteur le permet), FPS de base cible et plafond.
- Aperçu avant lancement : FPS natif attendu, FPS généré, latence estimée,
  avertissement quand le FPS de base est trop bas pour un résultat propre.
- Intégration à l'overlay natif : ajustement en partie quand le moteur le
  permet, sans redémarrer le jeu.
- Cohérence avec MangoHud et gamescope : plafond FPS, VSync et limiteur ne
  se contredisent pas ; un seul endroit décide du plafond effectif.
- Téléchargements de moteurs vérifiés par empreinte, versions épinglées,
  retour arrière possible, aucun binaire opaque non documenté.
- Diagnostic Crash Doctor : un crash lié à la frame generation est reconnu
  et le correctif proposé est de la désactiver pour ce jeu.

### Hors périmètre

- Pas de génération d'images maison : Quark intègre les moteurs existants.
- Aucune activation par défaut : opt-in par jeu ou par valeur par défaut
  explicitement choisie.

### Critères d'acceptation

- Activer MAKO 2× sur un jeu compatible, lancer, vérifier le FPS généré
  dans MangoHud, désactiver et retrouver le comportement d'origine.
- Sur un matériel incompatible, le réglage explique pourquoi au lieu
  d'échouer au lancement.
- Frame generation éteinte : aucun processus, aucune variable et aucun
  surcoût mesurable.


## 7. Éditeur MangoHud visuel

### Objectif

Configurer le HUD MangoHud en voyant le résultat, au lieu de cocher des
cases à l'aveugle : un aperçu fidèle du HUD sur un fond de jeu, des presets
prêts à l'emploi, et le même réglage applicable par défaut ou jeu par jeu.

### Déjà présent, à ne pas refaire

- Activation MangoHud par jeu et options détaillées déjà modélisées :
  position, taille de police, opacité du fond, touche d'affichage, limite
  FPS, couleur des FPS et une vingtaine de métriques (FPS, frametime, GPU,
  CPU, températures, charges, RAM, VRAM, batterie, réseau, ventilateur,
  résolution, moteur, API, taux de rafraîchissement, nom du GPU, pilote
  Vulkan, Wine), traduites en `MANGOHUD_CONFIG` au lancement.
- Compteur FPS global discret, activé par défaut, distinct des options
  MangoHud propres à un jeu.

### Périmètre restant

- Aperçu en direct : le HUD est dessiné tel qu'il apparaîtra en jeu, sur un
  fond représentatif, avec des valeurs d'exemple animées ; chaque réglage
  met l'aperçu à jour immédiatement.
- Placement visuel : glisser le HUD aux six positions, marges horizontale et
  verticale, disposition horizontale ou verticale, colonnes.
- Apparence complète : couleurs du texte, du fond, des étiquettes et des
  valeurs par métrique, arrondi des coins, bordure, police et graisse,
  espacement, icônes, ordre des métriques par glisser-déposer.
- Métriques manquantes : FPS moyen et 1 % low, temps CPU et GPU séparés,
  consommation électrique, horloge, nom du jeu, version de Proton,
  seuils de couleur selon la charge et la température.
- Presets fournis (discret, complet, Deck, diagnostic) et presets
  personnels nommés, applicables en un clic, exportables et importables.
- Portée claire : valeur par défaut globale, surcharge par jeu, retour à
  l'héritage, badge « modifié » comme les autres réglages de jeu.
- Cohérence frame generation et plafond FPS : l'éditeur affiche le plafond
  effectif et signale les conflits avec gamescope ou le limiteur du moteur
  de frame generation.
- Import d'une configuration MangoHud existante (`~/.config/MangoHud`) et
  export vers ce format, sans écraser la configuration de l'utilisateur
  sans aperçu et sauvegarde.

### Hors périmètre

- Pas de HUD maison : MangoHud reste le moteur d'affichage, Quark ne fait
  que le configurer. L'overlay natif du chantier 1 est un sujet séparé.
- Aucun réglage appliqué sans aperçu de ce qui changera.

### Critères d'acceptation

- Ouvrir l'éditeur, déplacer le HUD, changer couleurs et métriques, lancer
  un jeu et retrouver exactement l'aperçu.
- Appliquer un preset par défaut, surcharger un jeu, puis revenir à
  l'héritage sans perdre le preset.
- Importer une configuration MangoHud existante et la réexporter sans
  perte des clés prises en charge ; les clés inconnues sont signalées,
  pas silencieusement supprimées.

## Ordre de réalisation suggéré

1. **Support complet RecompLauncher et Quiver** : le catalogue RecompLauncher
   et l'installation existent déjà ; Quiver, le cycle de vie et l'import
   ferment l'écart.
2. **Frame generation** : réglage par jeu borné, moteurs existants, bénéfice
   immédiat sur les jeux plafonnés.
3. **Éditeur MangoHud visuel** : les options existent déjà dans le cœur ;
   il manque l'aperçu, les presets et l'apparence complète.
4. **Galerie de thèmes et éditeur visuel** : livrée en 4.3.0, export/import en
   4.3.2 ; confort et thèmes clairs restent à faire.
5. **Overlay natif** : gros morceau technique, à faire quand la native est
   stabilisée comme version principale ; la frame generation s'y branche
   ensuite pour l'ajustement en partie.
6. **Intégration Sunshine** : dépend de l'overlay et des profils d'affichage
   pour être vraiment confortable.
7. **Plugins WASM** : chantier de plateforme, à cadrer tôt (API, permissions)
   mais à livrer quand les points d'extension sont stabilisés par les
   chantiers précédents.

## Déjà livré, retiré de cette roadmap

- Collections intelligentes et coach backlog : livrés en 4.1.0, retirés en
  4.2.0.
- Crash Doctor : livré en 4.2.0.
- Gestion du stockage : livrée en 4.2.0, regroupée dans l'onglet Disque en
  4.3.0.
- Galerie de thèmes et éditeur visuel : première étape livrée en 4.3.0, le
  reste est suivi dans le chantier 4 ci-dessus.
