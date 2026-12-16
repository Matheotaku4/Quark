# Vérification de Quark 3.4.0

Date : 2026-12-16.

## Corrections vérifiées

- **Instantanés cloud Epic sans dossier choisi.** Le dossier de sauvegarde d'un
  jeu Epic est résolu par `epic_bridge::save_target_path` (`epicdl`) avant la
  résolution de conflit et la restauration. Les sauvegardes externes d'epicdl
  sont adoptées via `cloud_saves::import_snapshot`, listées dans **Sauvegardes**
  et restaurables. Un test couvre l'import, la liste et la restauration d'un
  instantané Epic externe.
- **Journal et sauvegardes.** Les écritures du journal cloud et des marqueurs
  sont sérialisées par `SYNC_FILE_LOCK`, les marqueurs sont écrits
  atomiquement, et une copie de sauvegarde partielle est supprimée après un
  échec. La restauration refuse les cibles système (`/etc`, `/usr`, etc.) et le
  dossier personnel ; une source d'instantané ne peut pas contenir le magasin.
- **Mises à jour des mods.** `mod_updates` renvoie `{ updates, errors }` et
  l'interface signale une vérification partielle. Un mod désactivé est mis à
  jour dans `.quark-mods/disabled/<id>/` sans écraser un fichier partagé actif.
- **Configuration epicdl.** La découverte de `config.json` est sérialisée dans
  `epic_bridge` : deux appels simultanés sur une configuration neuve ne se
  disputent plus le fichier temporaire. Vérifié par cinq exécutions complètes
  de la suite cœur avec des dossiers XDG neufs.
- **Boutiques, profils et interface.** Fusion Epic unifiée
  (`merge_epic_with_verified_installs`, chemin d'installation conservé),
  synchro qui rafraîchit seulement la boutique choisie, déconnexion GOG qui
  supprime `gogdl-auth.json`, import de profil en fusion qui garde les réglages
  et variables locales, bouton de synchro cloud actif pour un jeu Epic sans
  dossier choisi, cases à cocher traitées une seule fois, action **Ouvrir le
  dossier** du bilan de santé fiable même si la configuration est illisible.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` | OK |
| `cargo clippy --all-targets --locked -- -D warnings` (cœur) | OK |
| `cargo test --locked` (cœur) | 604 verts (602 + 2 parcours), 5 ignorés |
| `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` | OK |
| `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` | OK |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 46 verts (45 + 1) |
| `node --test ui-tests/*.test.mjs` | 104 verts |
| `node --check quark-tauri/ui/*.js` | OK |
| `tools/check-version.sh` | `Version alignée : 3.4.0` |

Vérification d'interface dans le harnais navigateur local (mock non suivi) :
bandeau et carte **Bilan de santé**, recherche des Réglages et `#gs-search`
d'un jeu, palette `Ctrl+K` avec résultats de réglages, journal cloud et
instantanés avec restauration, vérification et application d'une mise à jour de
mod, interrupteur `steam_auto_import` et clics du héros de l'Accueil. Non
vérifié : comptes Epic/GOG réels, manette, WebKitGTK/Tauri natif et import
Steam réel.

## Tests ajoutés

- `providers::cloud_saves::tests::un_instantane_epic_externe_est_importe_liste_et_restaure`
- `providers::cloud_saves::tests::la_restauration_refuse_les_cibles_systeme_et_le_dossier_personnel`
- `providers::cloud_saves::tests::le_journal_cloud_supporte_des_ecritures_simultanees`
- `extras::tests::la_restauration_epic_trouve_son_dossier_sans_choix_utilisateur`
- `mods::tests::verifier_les_mises_a_jour_garde_les_erreurs_partielles`
- `mods::tests::mettre_a_jour_un_mod_desactive_ne_touche_pas_un_fichier_partage`
- `backups::tests::une_copie_de_sauvegarde_partielle_est_nettoyee`
- `protondb::tests::les_notes_exposent_des_cles_neutres`
- Plus les tests des autres fonctionnalités du lot (bilan de santé, recherche
  de réglages, mises à jour des mods, import automatique Steam, clés API,
  accessibilité, redirections, Recomp SHA-256, captures, thèmes d'extension).

## Vérifications manuelles de ce lot

1. **Bilan de santé** : lancer Quark avec un dossier de sauvegarde absent ou
   Ludusavi non installé ; le bandeau apparaît, **Voir** ouvre **Réglages → À
   propos → Bilan de santé**, **Masquer** le cache pour la session. Tester
   **Relancer le contrôle** et au moins une réparation guidée (choisir un
   dossier de sauvegarde, ouvrir le dossier, ouvrir Proton).
2. **Recherche de réglages** : taper `cloud`, `sauvegarde` ou `disque` dans le
   champ des Réglages ; les cartes se filtrent et l'onglet correspondant
   s'ouvre sans perdre le focus. Tester le bouton d'effacement, les accents,
   `Ctrl+K` avec un nom de réglage, et `#gs-search` dans les réglages d'un jeu.
3. **Journal cloud et instantanés** : ouvrir **Sauvegardes** d'un jeu de
   boutique, déclencher une synchro et un conflit (**Garder les deux**), puis
   vérifier le journal et la liste des instantanés. Restaurer un instantané :
   confirmation, instantané de sécurité créé, sauvegarde locale remplacée. Avec
   un jeu Epic sans dossier de sauvegarde choisi, vérifier que le conflit se
   résout, que l'instantané apparaît dans la liste et que **Restaurer** le
   remet dans le dossier de sauvegarde trouvé automatiquement.
4. **Mises à jour des mods** : avec un mod installé ayant une version plus
   récente (Thunderstore, GameBanana ou Nexus), cliquer **Vérifier les mises à
   jour**, appliquer **Mettre à jour** puis **Tout mettre à jour**. Vérifier
   qu'un mod désactivé reste désactivé, qu'un fichier obsolète est retiré, qu'un
   fichier partagé reste en place et qu'une dépendance Thunderstore manquante
   est installée.
5. **Import automatique Steam** : laisser l'interrupteur actif, attendre ~20 s
   après le démarrage et vérifier l'import (toast et bibliothèque). Le
   désactiver dans **Boutiques & outils → Steam** : plus d'import automatique
   sans redémarrage, le bouton **Importer** fonctionne toujours. Retirer un jeu
   Steam de la bibliothèque, attendre un passage : il n'est pas réimporté ;
   **Importer** le réimporte.
6. **Clés API** : enregistrer une clé, cliquer **Effacer**, vérifier que
   l'interface indique la clé absente et que `credentials.json` ne la contient
   plus.
7. **Accessibilité** : ouvrir et fermer les modales au clavier, vérifier le
   piège de focus (`Tab`/`Shift+Tab`), le retour du focus à l'ouverture, le rôle
   `dialog`, `Échap` qui ferme seulement Wrapped, le bouton `B` de la manette
   qui demande confirmation dans les réglages de jeu modifiés, et qu'une case à
   cocher ne déclenche qu'un seul enregistrement.
8. **Import de profil** : importer un profil en mode **Fusionner** sur une
   configuration locale déjà remplie ; les réglages locaux et les variables
   d'environnement locales restent en place, seules les valeurs manquantes ou
   par défaut sont complétées.
9. **Boutiques** : déconnecter GOG et vérifier que `gogdl-auth.json` est
   supprimé ; lancer une synchro de bibliothèque et vérifier que l'interface
   reste utilisable et que les autres boutiques ne sont pas remplacées ; tenter
   une désinstallation pendant une partie (refus) puis vérifier qu'une
   désinstallation normale garde notes, statut et temps de jeu.

## Contrôles manuels restants

1. Connecter un compte Epic et un compte GOG dans **Réglages → Boutiques &
   outils**, puis vérifier bibliothèque, installation et déconnexion.
2. Synchroniser les sauvegardes cloud sur deux machines avec un vrai conflit
   (modifier la sauvegarde locale et la sauvegarde cloud) et vérifier le choix
   proposé.
3. Ouvrir un jeu GOG qui a des succès et vérifier la liste et le déblocage.
4. Ouvrir la fiche d'un jeu GOG installé et vérifier la ligne **Temps de jeu
   boutique** avec un profil public, puis avec un profil privé : la lecture
   doit répondre dans les deux cas.
5. Installer un jeu GOG dont le dossier publié est imbriqué (par exemple
   `Pack/Jeu`) et vérifier l'installation et le lancement.
6. Lancer Quark avec une vraie session graphique et vérifier l'interface.
7. Lancer `cargo tauri build` pour produire les paquets AppImage et `.deb`.

Ces contrôles n'ont pas été exécutés dans l'environnement de rédaction : pas de
compte réel, pas de manette, pas de serveur graphique ni de paquet Tauri
construit ici.
