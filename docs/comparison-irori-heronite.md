# Quark face à Irori et Heronite

Comparaison établie le 6 décembre 2026 à partir des dépôts publics
[`irori-app/irori`](https://github.com/irori-app/irori) et
[`RafaelGoulartB/Heronite`](https://github.com/RafaelGoulartB/Heronite), de
leurs README et de leurs documents `docs/FEATURES.md` / `docs/ARCHITECTURE.md`.
Quark est comparé à sa version 2.4.0.

## Ce que Quark fait déjà bien

- **Léger et natif.** Tauri 2 + WebView, un seul processus, pas de télémétrie.
- **Boutique Steam** avec offres, réductions, recommandations et recherche,
  sans compte Steam.
- **Boutiques** Epic Games, GOG et itch.io avec connexion, installation,
  réparation et désinstallation.
- **Catalogue RecompLauncher** intégré à la Boutique.
- **Découverte de mods** Thunderstore, GameBanana et Nexus Mods par jeu.
- **Sauvegardes Ludusavi** par jeu, avant/après session, et analyse globale au
  démarrage avec progression.
- **Métadonnées et illustrations** SteamGridDB, CDN Steam, RAWG et IGDB.
- **Six langues**, treize thèmes, extensions de recherche de sites.
- **Mises à jour signées** (SHA-256 + minisign) et rollback AppImage.

## Tableau comparatif

| Domaine | Quark 2.4.0 | Irori | Heronite |
| --- | --- | --- | --- |
| Interface | Tauri 2 / WebView | GPUI natif | GPUI natif |
| Plateformes | Linux x86_64 | Linux, macOS, Windows | Linux, Windows |
| Boutiques | Epic, GOG, itch.io ; Steam en catalogue | Steam, Epic, GOG, Amazon, itch.io, ZOOM, recomp, émulateurs | Steam, Epic, GOG, Amazon, itch.io, Xbox/Game Pass, Battle.net, EA, Ubisoft, Rockstar, émulateurs |
| Import Heroic/Lutris/Bottles/Faugus/Playnite | Non | Oui | Oui |
| Jeux locaux et scan de dossier | Oui | Oui | Oui |
| Wine/Proton | Détection de runtimes, préfixe par jeu, umu, options de lancement | Gestionnaire complet, builds GE/Proton-CachyOS/Wine-GE, linking Steam, rollback | Gestionnaire complet, builds, préfixes, Winetricks |
| Mods | Catalogue, installation Thunderstore, désinstallation ; liens GameBanana et Nexus | Installation, profils, FOMOD, conflits, `.ini` éditables, proxy Steam | Installation, overlay FUSE, profils, FOMOD, plugins Bethesda |
| Sauvegardes | Ludusavi par jeu et analyse globale au démarrage | Ludusavi par jeu, après session, minuteur, restauration | Ludusavi après session, intervalle, restauration, cloud |
| Sauvegardes cloud | Epic/GOG | Epic/GOG | Epic/GOG + synchronisation multi-PC |
| Émulateurs/ROMs | Non | Oui, 31 consoles, RetroArch cores | Oui, ROM scan, cores, save states |
| Manette / Big Picture | Mode Deck basique | Hub manette complet, Big Picture, overlay | Mode console complet, thèmes, overlay |
| Statistiques | Temps de jeu, sessions, graphiques | Tableaux de bord, journaux, année en revue | Statistiques, année en revue, backlog |
| Thèmes/extensions | 13 thèmes, extensions de recherche | 8 thèmes, éditeur, extensions | Thèmes bureau/console, add-ons |
| Langues | 6 | 19 | 6 |
| Mises à jour | AppImage signée + rollback | Paquets/AppImage signés, dépôts | AppImage/paquets signés |
| Télémétrie | Aucune | Aucune | Aucune |

## Écarts prioritaires pour Quark

1. **Mods installables.** Aujourd'hui Quark liste les mods mais ne les
   installe pas. Sans téléchargement, extraction, activation/désactivation et
   résolution de conflits, l'onglet reste une vitrine.
2. **Import d'autres lanceurs.** Heroic, Lutris, Bottles, Faugus et Playnite
   sont la première demande des nouveaux utilisateurs. Un import en lecture
   seule suffirait pour démarrer.
3. **Gestionnaire Wine/Proton.** Quark détecte et choisit un runtime, mais
   n'installe pas les builds, ne les met pas à jour et ne gère pas les
   préfixes inutilisés.
4. **Restauration et cloud des sauvegardes.** La sauvegarde existe ; la
   restauration est présente mais peu guidée, et la synchronisation cloud se
   limite à Epic/GOG.
5. **Émulateurs et Big Picture.** Irori et Heronite en font un pilier. Quark
   peut rester un lanceur de jeux PC et renvoyer vers EmuDeck/RetroDECK, mais
   doit le dire clairement.
6. **Statistiques et année en revue.** Quark a les données de sessions ; il
   manque une vue « année en revue » et un journal de jeu.

## Positionnement recommandé

Quark n'a pas besoin de copier les 31 consoles et les 19 langues d'Irori. Sa
place est un **lanceur Linux léger, rapide et lisible**, avec une boutique
Steam sans compte, les boutiques Epic/GOG/itch, des sauvegardes Ludusavi
fiables et une découverte de mods honnête. Les trois prochains chantiers à
fort impact sont l'installation des mods, l'import des lanceurs existants et
la restauration guidée des sauvegardes.
