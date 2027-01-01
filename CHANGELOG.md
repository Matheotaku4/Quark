# Changelog

Format inspiré de [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/).
Le projet suit [SemVer](https://semver.org/lang/fr/).

## [4.3.7] - 2027-01-01

Version de correction : les points restants du prompt 4.3.6 sont traités
(accessibilité clavier et manette, thèmes par fichier, damage Wayland,
images et mémoire, client HTTP, budget de performance). Aucune nouvelle
fonctionnalité de la feuille de route ; le format de configuration reste
compatible (`settings.reduce_motion` a une valeur par défaut). Deux mises à
jour de sécurité : `ammonia` 4.2.9 et `zbus` 5.19.3.

### Sécurité

- **ammonia 4.2.9** : mise à jour de `ammonia` (RUSTSEC-2026-0756 /
  CVE-2026-163707 : panique possible sur des blocs CSS profondément imbriqués
  dans un attribut `style` quand `filter_style_properties` est activé ; le
  `Builder::default()` utilisé par Quark n'active pas cette option et n'était
  donc pas affecté).
- **zbus 5.19.3** : mise à jour de `zbus` et `zbus_macros` (RUSTSEC-2026-0752 :
  un service D-Bus peut s'interbloquer en enregistrant un objet pendant qu'une
  interface est lue ; `ksni` 0.3.9 utilise zbus 5 pour l'icône de zone de
  notification).
- Lockfiles, `flatpak/cargo-sources.json` et la recette Flatpak suivent les
  deux mises à jour ; `cargo deny check` est vert pour le cœur et l'app native.

### Corrections et accessibilité

- **Crash Doctor** : l'analyse manuelle du journal tronque l'historique et
  supprime les sauvegardes des anciens correctifs seulement après une
  écriture réussie (helper `trim_and_save_history`), pour ne plus risquer de
  perdre une sauvegarde si l'enregistrement échoue.
- **Jaquettes** : bouton « Vider le cache » dans Réglages → Illustrations
  (`ArtworkCache::refresh_all`), qui vide les caches disque et mémoire,
  oublie les échecs mémorisés, abandonne les décodages différés, ignore les
  résultats déjà en vol et supprime les fichiers temporaires du cache disque ;
  le compteur d'octets ne compte plus deux fois une entrée remplacée et ne
  garde que les octets réellement restants si une suppression échoue.
- **Mineurs** : commentaire de damage corrigé dans `main.rs` (tuiles
  Wayland) ; attributs `allow(dead_code)` obsolètes retirés de `media.rs` et
  `window.rs`.
- **Accessibilité et clavier** : réglage « Réduire les animations »
  (`settings.reduce_motion`, défaut faux, ancienne config conservée) qui
  saute les défilements animés ; Tab amène l'élément focalisé à l'écran
  quand il est hors de la zone visible d'un `ScrollFrame` (`ui.rs`).
- **Manette** : la navigation Deck n'atteint plus les éléments hors de la
  zone visible d'une zone défilante (`Focusable::is_visible`) ; au bord, elle
  fait défiler la zone comme avant (`app_deck.rs`).
- **Thèmes par fichier** : import d'un fichier `.json`/`.quarktheme`
  (16 Kio max) par sélecteur ou texte collé ; export par dossier + nom via
  une modale, écriture atomique et exclusive (temporaire `create_new`,
  `sync_all`, puis renommage), 7 clés i18n pour les thèmes dans les six
  langues (11 clés ajoutées depuis la 4.3.6 avec le cache et la réduction des
  animations ; `theme_editor.rs`, `app_tools.rs`, `extra_modals.rs`,
  `settings.rs`).
- **Wayland** : le damage compare les tampons par tuiles de 64 px, fusionne
  les tuiles modifiées en rectangles disjoints (16 max) et envoie un
  `damage_buffer` par rectangle ; repli plein écran au-delà (`wayland.rs`).
- **Images et performances** : une illustration hors du clip courant n'est
  ni demandée, ni décodée, ni protégée en cache (marge du culling) ; pendant
  l'attente d'une source, le repli procédural est dessiné sans couche en
  cache ; budget mémoire de décodage abaissé de 192 Mio à 10 Mio (une
  bannière 1920×620 se décode seule, les jaquettes restent parallèles). Pic
  RSS `realistic` mesuré à 58,9–59,7 Mo sur 12 essais avec visuels de démo
  (53,2–54,3 Mo sur 6 essais sans), contre 70–81 Mo avant les correctifs et
  59,6 Mo au pire essai du budget. Seuils de `tools/perf-budget.sh` resserrés
  (dessin, conversion et pics RSS ; seuil `realistic` 62 Mo au lieu de 80).
- **Réseau** : client HTTP de téléchargement partagé par politique
  (`net::download_client_with`), utilisé aussi par l'updater (`update.rs`).
- **Tests** : 861 cœurs (5 ignorés, plus 2 `critical_flows` et 6
  `gog_cloud_e2e`) et 321 natifs (1 ignoré) ; 1 437 clés dans les six
  langues.

### Documentation et distribution

- Version 4.3.7 : manifestes, lockfiles (dont `fuzz/Cargo.lock`), README,
  site, métadonnées Flatpak (entrée datée), paquet AUR `quark-bin` (somme
  `LICENSE` réelle, archive `SKIP` sur le tag puis mise à jour depuis `main`),
  `whatsnew.body` dans les six langues, notes `docs/release-notes.md`, section
  « What's new in 4.3.7 » du wiki et fiche `docs/verification/4.3.7/README.md`.
  La recette Flatpak est épinglée sur le commit de contenu de la 4.3.7.

## [4.3.6] - 2026-12-31

Version de correction : les constats de l'audit 4.3.5 sont traités (timeouts
de téléchargement, verrous de jobs, restes de perte de données, Wayland et
images, synchros, AUR, updater, CI, performances par image). Aucune nouvelle
fonctionnalité de la feuille de route ; format de configuration et dépendances
inchangés.

### Corrections

- **Numéro unique et distribution** : le correctif post-tag de la 4.3.5
  (itch.io sans liste `owned_keys`, `fuzz/Cargo.toml`, documentation) part
  dans ce tag. Le dispatch manuel de `release.yml` refuse de publier une
  version dont le tag ou la release existe déjà ; la somme AUR de `LICENSE`
  est vérifiée sur le fichier publié et celle de l'archive est contrôlée
  quand elle est renseignée. `bump-version.sh` écrit la somme réelle de
  `LICENSE` et met à jour `fuzz/Cargo.lock` ; `check-version.sh` vérifie
  `LICENSE`, refuse `SKIP` sur `main` dès que le tag existe, et couvre le
  site, le wiki, `whatsnew.body` et `fuzz/Cargo.lock`. La procédure AUR
  post-publication est documentée et imposée par le contrôle.
- **Téléchargements** (`src/net.rs`, `src/mods/downloads.rs`,
  `src/artwork.rs`, `src/providers/itch.rs`, `quark/src/backend.rs`) : client
  de téléchargement dédié sans timeout total (connexion 15 s, inactivité de
  lecture 60 s, DNS public et redirections contrôlées) pour les mods, les
  illustrations, itch.io, les outils gérés et l'updater ; les appels API
  gardent leurs délais. Les clients HTTP publics et de téléchargement sont
  partagés par processus. Tests : transfert lent dépassant l'ancien délai et
  lecture sans activité abandonnée.
- **Verrou de préfixe par jeu** (`quark/src/app.rs`, `app_tools.rs`,
  `extra_maintenance.rs`) : registre de jobs indexé par identifiant de jeu,
  indépendant de la sélection et jamais réinitialisé à l'ouverture ; jetons
  de job vérifiés dans `CrashFixDone`/`CrashUndoDone` et `WinetricksRun`. Un
  job bloque lancement, archivage, déplacement, désinstallation, restauration,
  Btrfs, suppression ou fusion de fiche, vidage du cache et suppression de
  préfixe orphelin sur le jeu concerné. Le Winetricks manuel garde le même
  verrou, exige un préfixe isolé sans lien ni partage et sauvegarde les
  registres avant mutation (restaurés en cas d'échec). La modale Crash Doctor
  ne s'ouvre que sur une sortie anormale.
- **Restes de perte de données** (`src/crash.rs`, `src/storage.rs`,
  `src/disk.rs`, `src/maintenance.rs`) : après un archivage ou un déplacement
  partiellement supprimé, la restauration met de côté le dossier partiel et
  reprend, l'extraction passe par un dossier temporaire renommé, et le
  déplacement adopte la copie vérifiée (avertissement `storage.moveLeftover`).
  Un dossier générique partagé (`~/Games`…) est refusé en nommant son contenu
  étranger. Le trim Crash Doctor suit la persistance et un échec partiel garde
  l'entrée et sa sauvegarde annulable. Un préfixe partagé entre jeux ou des
  liens symboliques (`pfx`, `drive_c`, registres) sont refusés avant
  réparation, recréation ou Winetricks ; l'annulation exige un préfixe sûr,
  refuse une destination symbolique et affiche le chemin dans la confirmation.
  Les archives sont liées au nom du jeu, plafonnées à 1 Tio avec contrôle
  d'espace libre, empreinte SHA-256 pour `already_extracted` et ancêtres
  symboliques refusés. `remplace-{fix_id}` est nettoyé et un historique
  corrompu n'est jamais réécrit. Les identifiants de jeu sont assainis au
  chargement et canonicalisés avant tout `starts_with`.
- **Wayland, presse-papiers et images** (`quark/src/wayland.rs`,
  `images.rs`, `window.rs`, `x11.rs`, `media.rs`, `main.rs`) : l'écriture du
  presse-papiers Wayland se fait dans un fil court dédié (4 écritures en
  attente au plus) sans geler l'interface ; le plafond de 4 Mio est aligné
  avec X11 et la troncature UTF-8 est signalée. Lectures locales et cache
  disque bornés (64 Mio / 12 Mio), budget mémoire de décodage de 192 Mio et
  file de décodage bornée (4 simultanés, 32 en attente) ; cache disque borné
  à 512 Mio, TTL 30 jours, éviction, écriture atomique, échecs non mis en
  cache, entrées corrompues remplacées, rafraîchissement possible. Vidéo :
  stride paddé, buffering et gel détectés, cadence du flux, palier HLS sur la
  largeur physique ; IME appliqué atomiquement au `Done` avec texte
  environnant borné ; listes MIME bornées, délais de collage et de dépôt,
  multi-output ; damage X11 limité au sous-rectangle modifié. Sous Wayland, le
  raccourci de capture est désactivé avec un message vers le compositeur ;
  sous Flatpak, l'app-id Wayland suit `FLATPAK_ID`.
- **Synchros GOG et itch** (`src/providers/{gog,gog_library,itch}.rs`,
  `src/config/library.rs`, `quark/src/backend.rs`) : les fiches absentes ne
  sont supprimées que si la lecture de la bibliothèque est prouvée complète
  (page vide ou dernier lot atteint) ; une pagination coupée par un plafond
  reste conservatrice. Toutes les écritures de secrets passent sous le même
  verrou, y compris la migration des anciens champs Steam.
- **Updater** (`src/update.rs`, `quark/src/main.rs`) : la sauvegarde de
  l'ancien binaire reste jusqu'au premier rendu réussi du nouveau
  (`finish_startup`), un journal de remplacement restaure l'ancien binaire si
  le processus est coupé entre les renommages, la signature minisign est
  vérifiée en flux (blocs de 64 Kio, plafond 512 Mio) et les redirections
  sont limitées aux hôtes GitHub. Tests : chemin 3.7.4 → 4.3.6 complet,
  coupure entre renommages, transfert lent.
- **Cœur** : le dépassement du plafond de sortie du runner (4 Mio) tronque le
  journal sans transformer un succès en échec ; l'arrêt de session et Steam
  vérifie l'identité du PID (heure de démarrage, session, environnement du
  jeu) avant tout signal ; le parseur VDF est borné (8 Mio, profondeur 64,
  262 144 jetons) ; extraction itch en flux bornée ; `safe_folder` plafonné à
  80 octets ; temporaire d'unpack xz unique ; jeton de pont des succès par
  jeu (HMAC) et horodatage borné ; file de téléchargements atomique et pause
  respectée au redémarrage ; garde de downgrade `schema_version` ; fusions de
  synchro en `HashMap`.
- **Fuzz** : huit cibles (VDF, manifestes JSON, succès locaux, analyse de
  crash ajoutées), corpus de graines versionné, artefacts conservés par le
  workflow, déclenchement aussi sur les tags.
- **Performances par image** (`app.rs`, `views/*`) : signatures de
  bibliothèque et `library_entries()` en O(1) par révision, rails d'accueil
  mémoïsés, culling des cartes de réglages, de la galerie de thèmes, des
  succès, mods, téléchargements et cartes Stockage, filtre des mods sans
  `to_lowercase` par image, recherche de réglages normalisée une seule fois,
  aperçus de thèmes mis en cache. Mesure A/B isolée : bench `themes` 3,00 ms
  → 1,91 ms de moyenne, p95 5,11 ms → 2,20 ms ; `realistic` 3,26 ms → 2,02 ms,
  RSS stable. Sur l'arbre complet, pire des trois essais (VM partagée) :
  `themes` 4,40 ms, `realistic` 3,66 ms.
- **Natériel et mineurs** : autostart marqué `X-Quark-Managed=true` pour ne
  plus écraser un fichier créé à la main ; caches de texte bornés en octets ;
  verrous empoisonnés récupérés dans le backend ; tests i18n de parité des
  placeholders et des clés dynamiques ; `notify-send` documenté dans les
  trois formats ; `.desktop` harmonisés ; limites du bac à sable Flatpak
  dites dans le metainfo et le wiki ; inventaire `unsafe` rafraîchi.

### Documentation et distribution

- CI : construction Flatpak du code courant sur les branches (recette
  épinglée sur les tags), contrôle d'équivalence complet de l'arbre épinglé,
  dependabot (`/`, `quark/`, `fuzz/`, actions), MSRV de l'app native
  vérifiée, budget de performance jugeant chaque essai, assertions minimales
  sur les captures visuelles.
- Documentation alignée : compteurs de tests (860 cœurs, 5 ignorés, plus 2
  `critical_flows` et 6 `gog_cloud_e2e` ; 313 natifs, 1 ignoré), mesures README
  datées et étiquetées par version, section « What's new in 4.3.6 » du wiki,
  résumés du site, `docs/unsafe-audit.md`, `docs/optional-dependencies.md`,
  `flatpak/README.md` et procédure AUR.
- Version 4.3.6 : manifestes, lockfiles (dont `fuzz/Cargo.lock`), README,
  site, métadonnées Flatpak (entrée datée), paquet AUR `quark-bin` (somme
  `LICENSE` réelle, archive `SKIP` sur le tag puis mise à jour depuis `main`),
  `whatsnew.body` dans les six langues et fiche
  `docs/verification/4.3.6/README.md`.

## [4.3.5] - 2026-12-31

Version de fond : revue complète du projet, corrections de robustesse, de
sécurité et de cohérence, et optimisations par image, sans changement de
format de configuration ni de dépendance.

### Corrections

- **Réseau et validation** (`src/net.rs`, `src/config/types.rs`) : les IPv6
  dérivées ou réservées (IPv4 mappées ou compatibles, NAT64, `100::/64`,
  6to4, Teredo, site-local) sont refusées comme cibles publiques ; toutes les
  lectures HTTP (illustrations, HowLongToBeat, IGDB, RAWG, ProtonDB, Proton,
  Epic, mods) sont plafonnées en taille ; la validation d'un nom de variable
  d'environnement refuse les blancs, `=` et NUL.
- **Steam et succès** (`src/steamlib.rs`, `src/achievements_file.rs`) : un
  manifeste `appmanifest_*.acf` périmé (bit « installé » absent, jeu hors
  programme ou dossier absent) n'est plus compté comme installé ; les
  définitions de succès sont plafonnées à 4 Mio.
- **itch.io, recommandations et outils** (`src/providers/itch.rs`,
  `src/reco.rs`, `src/providers/tools.rs`) : la pagination des clés détenues
  compte la taille brute de la page avant dédoublonnage et s'arrête sur une
  page vide (une réponse sans liste `owned_keys` reste une erreur, corrigé
  dans la 4.3.6) ; les jeux proches sont dédoublonnés sans tenir compte de la casse
  et la fin de session résiste au débordement ; les fichiers temporaires
  utilisent un identifiant unique.
- **Wayland et fenêtre masquée** (`quark/src/wayland.rs`, `window.rs`,
  `main.rs`) : les offres de sélection et de dépôt en attente sont détruites
  proprement, sans mélange des types MIME ; la fenêtre masquée pompe aussi
  les requêtes de sélection X11 et le raccourci global.
- **Rendu, texte et médias** (`gfx.rs`, `ui.rs`, `text.rs`, `images.rs`,
  `media.rs`, `shots.rs`, `tray.rs`) : le dégradé AVX2 commence à son origine
  (`x0`), le canal alpha des glyphes respecte le clip arrondi, les zones
  défilantes conservent leur rayon, le bouton d'icône « fantôme » a ses états
  hover, actif et désactivé, `line_ranges` tient compte du crénage, le
  téléchargement d'images est lu en flux borné, la fermeture des
  bibliothèques GStreamer passe par un `Drop` unique, le son de capture reste
  non bloquant et la tirette tolère un verrou empoisonné.
- **Interface** (`app.rs`, `app_settings.rs`, `views/*`) : la détection des
  runtimes Proton n'a lieu qu'une fois (bouton « Détecter à nouveau »),
  `format_bytes` et les prix suivent la langue, les unités et les jours du
  Stockage sont traduits, le sélecteur de fichiers défile (molette, barre,
  sélection visible) sans cloner la liste, la palette et la modale Ajouter ne
  clonent plus leurs entrées, la fiche ne clone plus le journal et affiche
  l'avertissement de troncature, la fiche et les mods remettent le défilement
  à zéro au changement de page ou de recherche, la page des mods est bornée
  et enregistrée, la visionneuse de captures ne s'ouvre pas en démo, Big
  Picture trie une seule fois par image, la ligne de transfert de
  Mes jeux a sa hauteur et l'état « Échec » des téléchargements est traduit.
- **Divers** : l'échec d'installation d'un fournisseur nettoie sa progression,
  la suppression d'un jeu de boutique nettoie les quatre tables et enregistre,
  l'effacement d'un dossier de sauvegarde réinitialise l'horodatage de
  synchronisation, le cache vidé ne masque plus la vérification des fichiers,
  les métadonnées fusionnées n'écrasent plus les identifiants existants, le
  client HTTP est partagé, la recherche Steam utilise la langue des métadonnées
  et le pays de la boutique et les messages du banc d'essai citent `microfill`.

### Documentation et distribution

- Documentation alignée : compteurs de tests (277 natifs, 1 ignoré ; 824
  cœurs, 5 ignorés), socket `~/.config/quark/quark.sock`, import/export des
  thèmes, feuille de route, captures du README, recette Flatpak épinglée sur
  le commit de contenu, onglet Mods, « Game defaults », modules de
  l'architecture, dépendances optionnelles (`pulseaudio-utils` en
  `Recommends`) et workflow `fuzz.yml`.
- `tools/bump-version.sh` ne réécrit plus le résumé `bn` du site, met à jour
  les mentions `Quark <version>` des README et l'exemple d'envoi initial AUR ;
  `tools/check-version.sh` vérifie aussi la première section du CHANGELOG, la
  ligne `**Version <version>**`, la mention `Quark <version>` et le titre des
  notes de version.
- Version 4.3.5 : manifestes, lockfiles, README, site, métadonnées Flatpak,
  paquet AUR `quark-bin` (sommes `SKIP` avant publication) et fiche
  `docs/verification/4.3.5/README.md`.

## [4.3.4] - 2026-12-31

Version de correction : les runtimes anti-triche installés par Steam sont
détectés et la saisie Wayland fonctionne à nouveau sur KDE sans moteur de
saisie.

### Corrections

- **Runtimes anti-triche Steam** (`src/proton.rs`) : les dossiers
  `Proton BattlEye Runtime` et `Proton EasyAntiCheat Runtime` sont reconnus à
  partir de leur contenu réel. EasyAntiCheat range ses bibliothèques sous
  `v2/lib64/` et BattlEye expose `BEClient.so`/`BEClient_x64.so` à la racine
  et `v1/lib64/wine/beclient*.dll` ; aucun fichier `version` ni
  `compatibilitytool.vdf` n'est présent à la racine. La recherche de marqueurs
  descend jusqu'à quatre niveaux, reste bornée en entrées et ne suit pas les
  liens symboliques de dossier ; un dossier vide ou sans marqueur reste
  ignoré. Tests : `reconnait_les_runtimes_anti_triche_installes_par_steam`,
  `un_dossier_anti_triche_vide_ou_sans_contenu_reconnu_est_ignore`.
- **Saisie Wayland/KDE** (`quark/src/wayland.rs`) : le clavier XKB produit à
  nouveau le texte dans les champs même quand `zwp_text_input_v3` est activé.
  Le compositeur ne livre par `wl_keyboard` que les touches qu'un moteur de
  saisie n'a pas consommées (KDE sans fcitx5/IBus, par exemple) ; Quark jetait
  ces caractères et n'écrivait plus rien. Les `commit_string` et la
  pré-édition de l'IME restent traités. Test :
  `le_clavier_xkb_ecrit_dans_un_champ_meme_quand_le_text_input_est_actif`.
- **Distribution** : `tools/bump-version.sh 4.3.4` met à jour les manifestes,
  les README, le site et le paquet AUR `quark-bin` (sommes `SKIP` avant
  publication des assets) ; la recette Flatpak est épinglée sur le commit de
  contenu 4.3.4 et la fiche `docs/verification/4.3.4/README.md` accompagne la
  version.

## [4.3.2] - 2026-12-31

Version de robustesse et de performance : les risques de perte de données
relevés par l'audit 4.3.1 sont corrigés, Crash Doctor, les boutiques et la
distribution sont alignés.

### Corrections

- **Jobs stockage et Crash Doctor** : les tâches de fond ne remplacent plus la
  bibliothèque par un instantané ; seuls les chemins du jeu concerné (ou ses
  champs `env`/`proton`) sont reportés sur la fiche courante, donc une
  modification concurrente survit. Un jeu occupé par une tâche de stockage ou
  Crash Doctor ne peut plus être lancé, les deux familles s'excluent sur un
  même jeu et `running` est revérifié à la confirmation d'un correctif.
- **Archivage et déplacement** : un échec de suppression de la source après
  copie ou archivage vérifié ne supprime plus la copie ; elle reste indexée et
  le message donne son chemin. Un échec d'écriture d'index après restauration
  garde l'archive, marque le jeu installé, l'annonce et se termine proprement
  au nouvel essai.
- **Garde-fous de dossier** : un dossier descendant des données Quark, d'un
  préfixe, de la racine des sauvegardes ou d'une bibliothèque Steam est refusé,
  comme un dossier qui contient manifestement autre chose que le jeu (dossiers
  personnels, préfixe Wine, bibliothèque Steam).
- **Index d'archives** : un index corrompu n'est jamais écrasé par-dessus.
  La restauration valide l'archive (dans son dossier, liée au jeu), le dossier
  d'origine (non protégé), et l'extraction est bornée en fichiers et en octets ;
  liens, fichiers spéciaux et chemins hors périmètre sont refusés.
- **Crash Doctor** : historique borné en taille, chemins d'annulation validés
  (préfixe exact du jeu, sauvegarde dans `prefix-backups` avec le nom attendu,
  liens symboliques non suivis), historique enregistré avant toute mutation,
  sauvegardes des correctifs tronqués supprimées, réparation de préfixe et
  Winetricks soumis aux mêmes garde-fous que la recréation de préfixe.
- **Recettes Crash Doctor** : les motifs « high » exigent un contexte d'erreur,
  la ligne retenue est la dernière occurrence, une sortie rapide propre ne
  solde plus les correctifs, seuls les correctifs appliqués avant la session
  sont marqués aidés ou non aidés, la lecture du journal est bornée en octets
  réels.
- **Anti-triche** : ordre de priorité Steam, bibliothèques secondaires puis
  Heroic/Lutris indépendant du tri alphabétique, dossiers vides ou sans
  contenu reconnu ignorés, `XDG_*_HOME` relatifs ignorés, fichier `version`
  borné.
- **Epic Games** : une synchronisation partielle conserve les fiches absentes,
  le filtre Unreal/Fab ne retire plus de vrais jeux (mot « Fab », catégories,
  sous-chaînes).
- **Désinstallation Epic/GOG** : comparaison de chemins canonique avec
  développement de `~`, migration réparatrice des fiches déjà désinstallées,
  une édition locale volontaire (préfixe ou sauvegardes propres) est conservée.
- **X11 INCR** : délai des deux côtés, pas de réentrance, morceaux de plus de
  4 Mio, transferts sortants multiples sans troncature, masque
  `PROPERTY_CHANGE` retiré, troncature UTF-8 propre.
- **Thèmes** : `custom_themes` intégrés au profil portable, import JSON par
  collage et export JSON/CSS dans la galerie, `author`/`license` éditables et
  affichés, l'éditeur ne fige plus les valeurs non modifiées, lecture bornée
  avant le plafond de 64.
- **IME Wayland** : `delete_surrounding_text` compte des caractères et non des
  octets, et les suppressions suivent un `commit_string` dans l'ordre.
- **i18n** : 365 clés mortes retirées des six catalogues, trois phrases de
  sauvegarde cloud traduites, clés triées à nouveau, test de parité complète
  des clés et de l'ordre de tri.
- **Autostart** : chemin de l'AppImage (`APPIMAGE`) sous AppImage, activation
  refusée avec explication sous Flatpak (case inactive et message dédié),
  `Icon=quark` cohérent.

### Performances

- **Vue stockage** : lignes virtualisées, mise en page en cache par révision,
  plus de clone du rapport au dessin ni de `is_dir()` par jeu ; scénario bench
  `storage` à 650 jeux.
- **Scan stockage** : tailles mémoïsées par dossier, instantané compact au lieu
  de la bibliothèque complète, rescans concurrents et rapports périmés écartés.
- **Crash Doctor** : historiques et analyse de journal chargés en tâche de fond.
- **Images** : dimensions contrôlées avant décodage (24 Mpx, 8192 px), couches
  protégées bornées.
- **Allocations** : thème actif en `Arc` sans clone profond par image, galerie
  de thèmes construite une fois par révision, `tr()` sans `Box::leak`, table de
  colonnes du scaling fractionnaire en cache ; scénarios bench `crash` et
  `themes`.

### Distribution et documentation

- AUR : `bump-version.sh` met à jour sommes et `.SRCINFO` (ou `SKIP` explicite
  avant publication), `check-version.sh` vérifie `source=` et la cohérence des
  sommes, le metainfo ajoute une entrée sans écraser l'historique.
- Dépendances optionnelles unifiées (`docs/optional-dependencies.md`) : `.deb`
  avec `Recommends`/`Suggests`, AUR avec `libxkbcommon`, `winetricks` et
  `btrfs-progs`, sysdeps avec `gst-libav` et détection `dlopen`.
- CI release : dispatch manuel seulement depuis `main`, contrôle tag ↔ version
  Cargo avant publication, workflows fumée, perf et Flatpak relancés sur tag.
- Test de fumée Wayland : sélection posée avant le lancement en plus du cas
  après fenêtre, marges de temps élargies.
- Flatpak : runtime GNOME 51 aligné entre recette source et bundle, captures du
  magasin mises à jour, `flatpak/README.md` corrigé.
- Documentation : compteurs de tests et mesures à jour, liste CSS complète
  (`--success`/`--warning`), import/export des thèmes conforme à l'interface.

## [4.3.1] - 2026-12-30

Version de correction : les barres de recherche reçoivent à nouveau la saisie
et les runtimes anti-triche sont reconnus comme dans Heroic.

### Corrections

- **Barres de recherche (Wayland)** : `zwp_text_input_v3` n'est activé que
  lorsqu'un champ de texte a le focus clavier. Hors champ, le protocole est
  désactivé et le clavier XKB produit à nouveau le texte et les raccourcis
  (`/`, `Ctrl+F`, `Ctrl+K`) ; au changement de champ, le text-input est
  désactivé puis réactivé pour repartir d'un état de composition propre.
  (`quark/src/wayland.rs::update_ime`, test `l_ime_n_est_actif_que_pour_un_champ_focalise`,
  test de saisie `les_recherches_de_la_bibliotheque_et_des_reglages_recoivent_la_saisie`).
- **Détection des runtimes anti-triche** : en plus des racines Steam, les
  dossiers anti-triche sont cherchés dans chaque bibliothèque Steam déclarée
  par `libraryfolders.vdf` (`steamapps/common`) et dans les dossiers de
  runtimes Heroic et Lutris (natif, Flatpak, Snap Heroic,
  `XDG_CONFIG_HOME`/`XDG_DATA_HOME`). Les noms `BattlEye_Runtime`,
  `EasyAntiCheat_Runtime`, `battle_eye`, `easy_anticheat`, `eacruntime` et
  `eac_runtime` sont reconnus ; les doublons sont écartés.
- **Option « les deux »** : `AnticheatMode::Both` accepte aussi le dossier
  Heroic `eac_runtime` ; une seule variable d'environnement est écrite par
  anti-triche même si plusieurs dossiers correspondent, et le message
  d'erreur indique Steam, Heroic et Lutris.
- **Réglages du jeu** : la carte Compatibilité affiche deux cases
  indépendantes BattlEye et EasyAntiCheat, chacune avec son état
  (`détecté : chemin` ou `non détecté`) ; les runtimes anti-triche ne
  figurent plus dans les sélecteurs Proton (jeu et réglages par défaut).
  Deux libellés traduits dans les six langues (`gs.anticheatFound`,
  `gs.anticheatMissing`).

## [4.3.0] - 2026-12-30

Version de fonctionnalités : galerie et éditeur visuel de thèmes, finitions de
l'onglet Disque et correction des désinstallations de boutiques.

### Thèmes et apparence

- **Format de thème v1** : `src/config/theme.rs` (`CustomTheme`, 17 couleurs
  canoniques dont `--success` et `--warning`, arrondi 0–200 %, hauteur de ligne
  36–72 px, police Archivo ou DejaVu Sans, auteur et licence facultatifs),
  validation tolérante, identifiants `custom:<slug>` uniques (accents repliés),
  import/export JSON (`to_json_pretty`, `from_json`) et export CSS (`to_css`),
  exposés dans la galerie (`Importer JSON`, `Exporter JSON`, `Exporter CSS`,
  copie dans le presse-papiers), désérialisation tolérante de
  `settings.custom_themes`, 64 thèmes au plus.
- **Galerie** : cartes avec miniature réelle de l'interface, coche du thème
  actif, badges `Sombre`, `Clair` et `Personnalisé` ; `Créer un thème`,
  `Modifier` et `Supprimer` (confirmation) ; thèmes d'extension conservés.
- **Éditeur visuel** (`quark/src/views/theme_editor.rs`) : aperçu en direct des
  couleurs, de l'arrondi, de la hauteur des lignes et de la police, grille des
  17 couleurs, curseurs, ratio de contraste WCAG et avertissement, conservation
  de l'auteur et de la licence, validation à l'enregistrement.
- **Recherche des réglages** : mots-clés galerie, éditeur, personnalisé,
  couleur, police et contraste ; 43 libellés traduits dans les six langues.
- **Correction Epic** : les paquets Unreal Engine / Fab (namespaces `fab`,
  `fab-`, `fab_`, UUID) sont retirés du catalogue « Mes jeux » ; `fabraz` reste
  un jeu.

### Stockage et interface

- **Onglet Disque déplacé** de `quark/src/views/settings.rs` vers
  `quark/src/views/storage.rs`, mêmes identifiants de widgets et mêmes tests
  de recherche.
- **Carte Stockage unique** : « Vue par disque » (disques, barres par
  catégorie, seuil d'alerte) et « Entretien » (préfixes orphelins, jeux à
  vérifier, caches de shaders, total) réunis dans une seule carte avec
  `Actualiser` et `Analyser` ; les cartes Jeux, Suggestions, Archives et
  Doublons restent séparées. Aucune action retirée.
- **Crash Doctor (correction)** : les boutons de la page Réglages → Crash
  (déjà livrée en 4.2) sont dimensionnés pour leur libellé et ne sont plus
  tronqués (`Analyser le journal`, `Appliquer…`, `Annuler`).
- **Captures de référence** : vue `settings-crash` ajoutée à `--render` et à
  `tools/visual-captures.sh` ; données de démonstration pour Disque (deux
  disques, jeux, archive, suggestions, entretien, doublon) et Crash Doctor
  (plantages, diagnostic, correctifs).
- **Documentation** : README, wiki, site, plan 4.3, feuille de route et
  métadonnées Flatpak remis à jour ; captures du README refaites (galerie,
  éditeur, Stockage, Crash Doctor) et captures anglaises/françaises du wiki
  régénérées.

### Corrections

- **Désinstallation Epic Games / GOG** : l'adoption d'un jeu de boutique ne
  crée plus d'édition locale automatique en double. Après désinstallation, le
  jeu reste rattaché à sa boutique (édition inactive, sans exécutable) au lieu
  de basculer en jeu local. Les configurations existantes sont réparées au
  chargement lorsque la fiche de boutique est encore marquée installée et que
  son dossier existe : l'édition locale factice pointant sur le même exécutable
  est retirée ; une véritable autre édition locale installée ailleurs reste
  active. Les notes, favoris, temps de jeu et sauvegardes sont conservés. Un
  jeu déjà désinstallé en 4.2, dont la fiche de boutique n'est plus installée,
  reste en local jusqu'à suppression ou réadoption manuelle.

## [4.2.0] - 2026-12-30

Version de fonctionnalités : Crash Doctor et gestion du stockage. Les
collections dynamiques et le coach backlog livrés en 4.1.0 sont retirés.

### Crash Doctor

- **Capture automatique** : à la fin d'une session non arrêtée par
  l'utilisateur, le journal de session et le code de sortie sont enregistrés
  quand le jeu se termine anormalement (code non nul, signal) ou trop vite
  (moins de 60 s). La session suivante normale marque les correctifs en
  attente comme « a aidé » ; un nouveau crash les marque « n'a pas suffi ».
- **Analyse locale** : base de recettes versionnée (`src/crash_recipes.json`,
  13 recettes et un cas inconnu) couvrant DLL manquante, runtimes (vcrun,
  dotnet, physx), Media Foundation, Vulkan/DXVK/VKD3D, anti-triche, préfixe
  corrompu, disque plein, permissions et chemin. Diagnostic en langage clair,
  niveau de confiance, extrait du journal et numéro de ligne ; tout fonctionne
  hors ligne, aucun journal n'est envoyé.
- **Correctifs confirmés et annulables** : verbes Winetricks, override de DLL,
  changement de runtime Proton, variable d'environnement, réparation du
  registre du préfixe (sauvegarde puis retrait des registres et verrous) et
  recréation du préfixe (l'ancien est déplacé en sauvegarde). Chaque correctif
  est enregistré dans l'historique du jeu et peut être annulé.
- **Interface** : modale Crash Doctor ouverte depuis Réglages → Crash, le
  bouton de l'onglet Journal d'un jeu, ou automatiquement après un arrêt
  anormal ou un motif identifié ; historique des plantages et correctifs par
  jeu. Chaînes traduites dans les six langues.

### Gestion du stockage

- **Vue par disque** : montages lus dans `/proc/mounts`, barre empilée et
  barres par catégorie (jeux, préfixes, shaders, sauvegardes, outils, captures,
  données Quark) ; seuil d'alerte d'espace libre configurable (10 Go par
  défaut, 0 = désactivé, pas de 1 Go).
- **Détail par jeu** : taille d'installation, préfixe, shaders, sauvegardes et
  dernière partie, avec actions sûres confirmées : déplacer (copie vérifiée
  octet par octet puis bascule et mise à jour des chemins), archiver en
  `.tar.gz` vérifiée avec index et restaurer, désinstaller en gardant préfixe
  et sauvegardes, vider les shaders, ouvrir le dossier. Les jeux gérés par
  Steam ne sont ni déplacés ni archivés.
- **Compression Btrfs (zstd)** : proposée quand le dossier est sur Btrfs et que
  `btrfs` est disponible, avec gain estimé avant et espace libéré mesuré
  après (`btrfs filesystem defragment -czstd -r`).
- **Suggestions** : gros jeux non lancés depuis 180 jours, doublons entre
  boutiques, préfixes orphelins avec taille et âge, archives de jeux.
- **Alertes douces** : seuil libre par disque et avertissement avant un
  téléchargement vers un disque sous le seuil.

### Retiré

- **Collections intelligentes et coach backlog** : éditeur de collections,
  puces de filtre de la bibliothèque, carte du coach sur l'accueil et export de
  profil associé (`src/coach.rs`, `src/collections.rs`). Le champ `collections`
  d'une configuration ou d'un profil 4.1 reste toléré à la lecture et ignoré.

### Compatibilité

- Le format de configuration reste additif : `storage_free_alert_gb` a une
  valeur par défaut ; les champs des collections 4.1 sont ignorés sans erreur.
- Les journaux de crash et sauvegardes de préfixes vivent dans
  `~/.local/share/quark/crashes/` et `~/.local/share/quark/prefix-backups/`,
  les archives de jeux dans `~/.local/share/quark/archives/`.

### Tests

- Cœur : 780 tests unitaires (5 ignorés), 2 tests `critical_flows` et 6 tests
  `gog_cloud_e2e` ; tests Crash Doctor (recettes, proposition, application et
  annulation des correctifs, historique) et stockage (analyse, déplacement,
  archivage et restauration, compression, alertes).
- Natif : 233 tests passés, 1 ignoré (flux HLS réseau) ; `cargo fmt --check`,
  Clippy `-D warnings`, `check-version.sh` et `check-flatpak.sh` verts.

## [4.1.0] - 2026-12-30

Version de fonctionnalités : collections intelligentes, coach backlog et
correctifs d'interface.

### Collections et coach

- **Collections intelligentes** : règles combinables en ET/OU (boutique,
  statut, favori, tag, genre, installé, temps de jeu min/max, pas lancé depuis
  N jours, jamais lancé), quatre modèles (backlog installé, oubliés, favoris
  installés, terminés), éditeur visuel avec aperçu du nombre de jeux
  correspondants et suppression confirmée.
- **Bibliothèque** : puces des collections épinglées et de la collection active
  sous la recherche (liste et grille), combinaison avec la recherche et les
  filtres existants, résolution immédiate par le cache invalidé quand les
  règles changent.
- **Coach backlog** : carte sur l'accueil avec budget de temps (30 min, 1 h,
  soirée), humeur (détente, défi, histoire, multijoueur) et envie (nouveauté,
  reprise),   suggestion d'un jeu installé non terminé, raisons affichées,
  bouton « Un autre » (écarte le jeu affiché tant qu'un autre jeu est
  éligible) et compteurs backlog/installés.
- **Persistance** : les collections vivent dans `config.json` et sont
  exportées/importées avec les profils portables ; les règles sont traduites
  dans les six langues.

### Interface et plateforme

- **Pré-édition IME (Wayland)** : le texte en cours de composition est affiché
  souligné au curseur du champ actif, sans modifier sa valeur avant validation.
- **Presse-papiers X11** : protocole INCR (ICCCM) dans les deux sens pour les
  grandes sélections ; collage limité à 4 Mio.
- **Test de fumée Wayland en CI** : Weston sur Xvfb avec `wl-clipboard`
  vérifie le backend Wayland, les images présentées et l'offre de
  presse-papiers.
- **Documentation** : pages d'installation, dépannage, Proton/Wine et sécurité
  remises à jour pour l'interface native ; fiche de vérification 4.0.1.

### Maintenance

- **Actions GitHub** : montées des actions (checkout, cache, artefacts,
  pages, release) ; la PR Dependabot sur la chaîne d'outils Rust est remplacée
  par des pins explicites (1.89.0 MSRV, 1.101.0 ailleurs).
- **Verrou de l'application** : `epicdl` aligné sur `354c73c` et sources
  Flatpak régénérées.
- **Tests** : 234 tests natifs et 770 tests du cœur verts ; Clippy et fmt
  propres.
- **Limites restantes documentées** : raccourci global Wayland limité au focus
  (pas de portail GlobalShortcuts), AT-SPI non implémenté, XIM X11 absent,
  scaling fractionnaire Wayland logiciel (upscale), presse-papiers Wayland
  écrit en un bloc bloquant, CSS limité aux variables.

## [4.0.1] - 2026-12-29

Version de maintenance : correctif du plantage Wayland et mise à jour de
sécurité des dépendances D-Bus.

### Corrigé

- **Wayland (presse-papiers et glisser-déposer)** : la réception d'un
  événement `wl_data_device.data_offer` ne provoque plus de panique au
  démarrage (`Missing event_created_child specialization for event opcode 0 of
  wl_data_device`). L'offre reçoit sa spécialisation `event_created_child!` et
  un test de régression couvre l'opcode 0.
- **Sécurité (RUSTSEC-2026-0741)** : `zbus` 5.19.2, `zvariant` 5.15.2 et
  `zvariant_utils` 4.2.1 remplacent `zvariant` 5.15.1 ; les sources Flatpak
  (`cargo-sources.json`) sont régénérées et le manifeste est épinglé sur le
  commit corrigé.

## [4.0.0] - 2026-12-29

Version majeure : l'application native Rust devient la version principale et
unique, renommée **quark**, et remplace la version Tauri sur `main`.

### Renommage et distribution

- **Nom unique `quark`.** Binaire, crate, dossier `quark/`, `.desktop`
  (`Exec=quark`, `StartupWMClass=quark`), app_id Wayland, WM_CLASS X11,
  autostart `quark.desktop` (l'ancien `quark-native.desktop` est supprimé) et
  archive de release `quark/quark` attendue par l'updater. `quark --version`
  imprime `Quark 4.0.0`.
- **Version 4.0.0** partout (Cargo, lockfiles, metainfo, AUR, site, README).
- **Packaging natif** : archive tar.gz, paquet `.deb`, AppImage (appimagetool
  1.9.1 épinglé), bundle Flatpak, recette Flatpak/Flathub (`cargo-sources.json`
  régénéré depuis `quark/Cargo.lock`) et recette AUR `quark-bin` sans WebKitGTK
  ni GTK (dépendances : glibc, libgcc ; le reste en optionnel).
- **CI** : `rust.yml` et `visual.yml` tournent sur `main`, `refonte-native` et
  `release/**` avec Rust 1.101.0 épinglé, fmt + clippy + tests ; nouveaux
  workflows `release.yml`, `flatpak.yml` et `perf.yml` ; `fuzz`, `pages` et
  `wiki` conservés.
- **Documentation** : README racine et `quark/README.md` fusionnés et mis à
  jour (paquets, limites, CSS, performances) ; notes de version et wiki à jour.

### Interface et plateforme

- **Presse-papiers natif** : Ctrl+C/X/V dans tous les champs texte sur Wayland
  (`wl_data_device`) et X11, en conservant Ctrl+A, la sélection et la
  suppression par mot.
- **Navigation clavier** : Tab/Shift+Tab parcourt les éléments focusables des
  vues, modales et réglages, avec anneau de focus visible.
- **Manettes evdev** : lecture de `/dev/input/event*` en plus de l'API joystick
  `/dev/input/js*`.
- **Scaling Wayland** : échelle fractionnaire (`wp_fractional_scale_v1` +
  `wp_viewporter`) et échelle entière `wl_output` ; rendu logique mis à
  l'échelle dans le tampon physique.
- **IME Wayland** : prise en charge de `zwp_text_input_v3` (texte validé et
  suppression ; la pré-édition n'est pas dessinée).
- **Drag & drop** : dépôt d'une image pour remplacer l'illustration du jeu
  ouvert, d'un exécutable pour préremplir le formulaire d'ajout, sinon message
  clair.
- **CSS personnalisé** : en plus des couleurs hexadécimales, les rayons
  (`--radius-sm/md/lg/--radius`), la hauteur des lignes de bibliothèque
  (`--row-h`) et la police d'interface (`--font-ui`) sont appliqués.
- **Profils de lancement nommés** : éditeur complet dans Réglages → Général
  (créer, renommer, modifier, dupliquer, supprimer, choisir le profil actif).
- **Menu Deck « Téléchargements »** : ouvre la modale des transferts au lieu de
  la vue complète ; le bouton Wine ouvre toujours la modale Proton.
- **Bibliothèque** : sélection automatique du premier jeu à l'ouverture.
- **Vidéo** : débit HLS adapté à la taille du lecteur (360p sous 500 px, 720p
  sous 1000 px, 1080p au-delà ou en plein écran), mis à jour à chaud.
- **Mes jeux** : dessin optimisé (plage visible, bordures et allocations),
  rendu identique, temps médian de 2,15–2,31 ms à 1,48–1,80 ms sur 650 jeux.

### Qualité et limites documentées

- 230 tests natifs + suite du cœur verts, `cargo fmt --check` et
  `cargo clippy --all-targets -- -D warnings` propres des deux côtés ; un test
  réseau HLS réel reste ignoré par défaut.
- Limites explicitées dans les README : raccourci global Wayland limité au
  focus, AT-SPI non implémenté, pré-édition IME non dessinée, XIM X11 absent,
  pas d'INCR X11, upscale logique du scaling fractionnaire, plafond 60 img/s,
  CSS limité aux variables, GStreamer optionnel, permissions evdev.

## [3.7.4] - 2026-12-24

Version de fonctionnalités : overlay FPS sans point rouge et réglages en jeu
regroupés dans un onglet dédié.

### Overlay FPS

- **Point rouge de journalisation masqué.** MangoHud dessine un point rouge
  dès que la journalisation est active, et il recouvrait les derniers chiffres
  du compteur. L'overlay utilise maintenant une fenêtre MangoHud large et des
  décalages par position pour garder ce point hors écran, sans désactiver la
  journalisation : les FPS moyens restent calculés.
- **Opacité du fond retirée.** Un fond opaque aurait couvert tout l'écran avec
  la fenêtre large ; le compteur reste sans fond, comme celui de Steam.
- **Compatibilité.** Les huit positions, la taille de police (8 à 72 px), la
  couleur et la touche F8 sont conservées. Les configurations existantes
  restent lisibles ; l'ancien champ d'opacité du fond de l'overlay est ignoré.

### Réglages

- **Nouvel onglet In game.** Les cartes Overlay FPS, Captures d'écran,
  Notifications et Sauvegardes cloud quittent Valeurs par défaut pour
  l'onglet In game des paramètres globaux, avec la recherche de réglages.

## [3.7.3] - 2026-12-24

Version de maintenance : fiabilité des sauvegardes, des archives, des mises à
jour et des sessions, sécurité des entrées, efficacité de l'interface et
contrôles de maintenance partagés. Aucun gain de vitesse n'est annoncé : les
mesures reproductibles servent de référence avant/après.

### Fiabilité

- **Sauvegardes cloud et instantanés.** Verrouillage par ressource pour
  sérialiser synchronisations et restaurations ; les erreurs d'un fournisseur
  sont conservées et affichées sans vider le cache local ; les instantanés
  sont préparés dans un dossier de staging ignoré par le listing, leurs
  métadonnées durables sont écrites puis le dossier est renommé atomiquement
  vers son identifiant définitif ; une restauration refuse tout instantané non
  vérifié ou altéré, vérifie la copie préparée et l'ancien état est restauré
  en cas d'échec. Les restes d'une création interrompue sont nettoyés, les
  marqueurs de purge et de restauration interrompus sont repris ou annulés
  sans suppression hasardeuse, et le bouton Restaurer reste désactivé pour un
  instantané non vérifié.
- **Extraction d'archives et mods.** Extraction dans un dossier de staging,
  contrôle des chemins et des tailles, publication atomique avec rollback,
  annulation coopérative et nettoyage en cas d'archive corrompue ; les liens
  symboliques nécessaires à Proton sont conservés sans permettre d'écrire
  hors de la destination.
- **Mises à jour.** Téléchargement dans des fichiers temporaires exclusifs
  (`create_new`, droits `0600`) aux noms uniques ; signature, somme, archive et
  version sont entièrement validées avant de toucher au binaire installé. Un
  échec de relance restaure l'ancien binaire, les archives, signatures et
  temporaires sont nettoyés, et une seule sauvegarde est conservée.
- **Configuration et bibliothèque.** Lecture et écriture plafonnées à 64 Mio ;
  avant toute migration, une copie de secours privée (`0600`) est vérifiée
  octet par octet. Si elle échoue, la migration est entièrement annulée, y
  compris les migrations d'onglet, de secrets et la réécriture des champs
  hérités ; une sauvegarde ultérieure d'un ancien schéma refait d'abord une
  copie vérifiée. Écritures atomiques avec `fsync` du fichier et du dossier ;
  les champs
  inconnus sont préservés là où c'est prévu ; une configuration illisible ou
  tronquée passe en lecture seule et affiche un message clair sans divulguer
  les secrets.
- **Processus, sessions et Steam.** Identité des processus vérifiée sous Linux
  par PID et heure de démarrage `/proc`, marqueurs et battement de cœur pour
  distinguer une session active d'une session interrompue ; un démarrage ne
  récupère ni ne supprime jamais le marqueur d'une session encore vivante, et
  un groupe dont le chef a une autre heure de démarrage est traité comme un
  PID réutilisé ; réservation du lancement Steam pour éviter les doubles
  lancements.
- **Fournisseurs et interface.** Une réponse vide ou une erreur réseau
  n'efface plus la bibliothèque en cache et produit un avertissement
  structuré ; les succès partiels Epic sont signalés. Les listes et
  bibliothèques de boutiques restent cohérentes avec leurs installations.

### Sécurité

- **Images et ressources bornées.** Un décodeur partagé limite les images à
  8192 px de côté, 64 Mio alloués et 64 Mio de fichier ; il est utilisé pour
  les jaquettes, réalisations, imports et toute image distante avant
  enregistrement ; les dimensions supérieures à 8192 px sont aussi refusées
  par le filtre d'artwork. Le protocole d'assets Tauri plafonne les fichiers à
  64 Mio et refuse les dossiers.
- **Entrées et erreurs.** La construction du client HTTP renvoie désormais une
  erreur au lieu de paniquer ; les `unwrap()` et `expect()` dangereux du code
  de production sont supprimés ou remplacés par une propagation d'erreur. Des
  tests locaux vérifient les réponses lentes, coupées, tronquées, trop
  volumineuses ou invalides, les permissions refusées, les fichiers sources
  absents et la non-divulgation de secrets factices dans les erreurs et
  journaux.
- **Extensions et thèmes.** Les extensions restent déclaratives : aucun code,
  script ou HTML arbitraire n'est exécuté ; les thèmes ne fournissent que des
  couleurs hexadécimales validées, appliquées comme variables CSS, et les
  noms sont échappés à l'affichage.

### Efficacité et mémoire

- **Cache de l'interface.** Nouveau cache `QuarkCache` limité à 32 entrées par cache nommé,
  durée de vie de 10 minutes, éviction LRU et invalidation aux changements de
  bibliothèque (limite appliquée à chaque cache nommé) ; le rafraîchissement
  périodique de 15 s ne redessine plus
  l'interface que si l'état des jeux en cours change.
- **Référence de performance.** `examples/bench_quark.rs` mesure chargement,
  recherche, tri, sérialisation, persistance, instantanés, validation,
  empreinte, extraction et lecture de succès sur une bibliothèque synthétique
  reproductible, sans seuils machines.

### Qualité, build et documentation

- **MSRV vérifiée.** Le cœur est déclaré et vérifié avec Rust 1.89 ; les
  dépendances Tauri 2.12 verrouillées exigent Rust 1.90, déclaré et vérifié
  dans `quark-tauri/Cargo.toml`. La CI teste les deux versions.
- **Contrôles partagés.** `tools/ci-rust-checks.sh` centralise formatage,
  Clippy, tests Rust et interface pour `rust.yml` et `release.yml`, et ajoute
  `--all-features` au Clippy du cœur.
- **Architecture.** Les gros modules n'ont pas été découpés pendant cette
  version de maintenance : la décision et les tailles sont documentées dans
  `docs/verification/3.7.3/README.md`.
- **Stabilité des tests.** Les tests qui partagent le cache global des flux de
  recherche sont sérialisés par un verrou de test ; le test de cache ne peut
  plus être vidé par un test voisin pendant son exécution.

### Compatibilité

- Les configurations, profils, bibliothèques et sauvegardes existants restent
  lisibles ; les temporaires orphelins des versions précédentes sont nettoyés
  au lancement ou lors de l'opération suivante.
- Les versions minimales de compilation sont désormais Rust 1.89 pour le cœur
  et Rust 1.90 pour l'interface Tauri.

### Tests

- 736 tests unitaires du cœur (5 ignorés), 2 tests `critical_flows`, 6 tests
  `gog_cloud_e2e` avec le vrai binaire gogdl, 57 tests unitaires Tauri et
  1 test de sécurité Tauri.
- 143 tests JavaScript, dont le cache borné et les traductions ; Clippy,
  Rustfmt, `cargo deny`, `check-version.sh` et `check-flatpak.sh` verts.
  Résultats détaillés et limites dans `docs/verification/3.7.3/README.md`.

## [3.7.2] - 2026-12-23

Version de fonctionnalités : overlay FPS personnalisable, FPS moyens par jeu
dans l'Aperçu et barre de bibliothèque repensée.

### Ajouté

- **Overlay FPS personnalisable.** Un compteur MangoHud `fps_only` est affiché
  dans les jeux lancés par Quark via la couche Vulkan implicite de MangoHud
  (jeux Windows avec Proton/umu et jeux Vulkan natifs ; OpenGL natif et
  wined3d nécessitent le wrapper `mangohud`) : activé par défaut, de la
  taille du compteur de Steam (16 px, vert, sans fond, en haut à gauche) et
  basculé par F8. Les
  réglages **Paramètres → Valeurs par défaut → Overlay FPS** permettent de
  changer la touche (`F8`, `Shift_L+F8`…), la position (huit ancres), la taille
  du texte (8 à 72 px), la couleur hexadécimale et l'opacité du fond (0 à
  100 %). Les options MangoHud propres au jeu gardent la main sur le HUD ; des
  variables `MANGOHUD` ou `MANGOHUD_CONFIG` saisies à la main ne sont jamais
  écrasées. Le paquet `mangohud` doit être installé.
- **FPS moyens dans l'Aperçu.** Pendant chaque session, MangoHud journalise
  les mesures dans un dossier temporaire par jeu ; à la fin de la session,
  Quark calcule la moyenne (`1000 / moyenne(frametime)`, repli sur le résumé
  MangoHud), l'enregistre dans `PlaySession.fps_avg`, puis supprime les
  journaux bruts. La fiche du jeu affiche **FPS moyens**, moyenne pondérée par
  la durée de toutes les sessions qui ont un relevé.
- **Sélecteurs de la bibliothèque.** Le pied de la colonne est une grille de
  trois colonnes : **Trier par**, le bouton **+** centré, puis **Regrouper
  par**, les deux sélecteurs ayant exactement la même largeur et la même
  hauteur. Un clic ouvre la liste ; maintenir le clic puis relâcher sur une
  option la choisit, et un clic simple sur l'option fonctionne aussi. Les
  flèches, Entrée, Espace et Échap sont pris en charge. Libellés et notes de
  version traduits dans les six langues.

### Sécurité

- **Assainissement HTML.** La dépendance `ammonia` passe de 4.2.6 à 4.2.7
  (RUSTSEC-2026-0716, balises `math`/`set`). L'assainisseur des notes de
  version de Quark n'autorisait déjà ni `math` ni `set` ; la mise à jour
  supprime l'alerte de l'audit des dépendances.

### Compatibilité

- Les configurations existantes se chargent sans changement : `fps_overlay`
  a des valeurs par défaut (activé, F8, 16 px, vert, sans fond, haut gauche).
- `PlaySession.fps_avg` est optionnel et omis quand il est vide : les
  bibliothèques et profils existants restent lisibles, et les nouveaux fichiers
  restent lisibles par 3.7.1.
- Les moyennes ne portent que sur les nouvelles sessions ; les anciennes
  sessions n'ont pas de relevé. La moyenne est enregistrée à la fin normale
  d'une session ; après un arrêt brutal, les journaux temporaires sont
  supprimés au lancement suivant sans moyenne.

### Tests

- Tests Rust pour les valeurs par défaut et la validation de l'overlay,
  l'injection MangoHud, la priorité des options par jeu et des variables
  utilisateur, la lecture des journaux CSV (journal principal, résumé, journaux
  multiples, lignes invalides), le nettoyage et la moyenne pondérée.
- Tests JavaScript pour la carte de réglages, l'entrée de l'Aperçu, la grille
  du pied de page, la sélection clic maintenu + relâcher, le clavier et les
  traductions.

## [3.7.1] - 2026-12-22

Version corrective et de sécurité : protection des fichiers lors des mods,
limites de téléchargement, délais des processus externes, conflits Epic,
instantanés et réseau.

### Corrigé

- **Désinstallation des mods.** Le manifeste enregistre le SHA-256, la présence
  d'un fichier d'origine et une copie de cet original. La désinstallation ne
  supprime que les fichiers encore identiques au manifeste, restaure les
  originaux remplacés, conserve les fichiers modifiés ou remplacés par un lien
  symbolique, garde une copie de récupération et ne touche pas aux fichiers
  partagés avec un autre mod actif. L'interface demande une confirmation
  explicite lorsque des fichiers modifiés ou ambigus sont détectés.
- **Installation et mise à jour des mods.** Écritures préparées puis atomiques,
  journal et restauration après arrêt brutal, refus des conflits de fichiers
  partagés entre mods actifs, sauvegarde des originaux par mod. Les anciens
  manifestes sont mis en quarantaine dans `.quark-mods/recovery/` sans
  suppression de fichiers.
- **Téléchargements itch.io.** Plafond de 20 Gio sur la taille annoncée et sur
  les octets réellement reçus, comptage sans `Content-Length`, refus des
  réponses tronquées, annulées ou trop grandes, nettoyage des temporaires
  uniques et privés, création atomique du dossier et préservation d'une
  installation existante en cas d'échec.
- **Timeouts des processus externes.** Ludusavi (15 min pour sauvegarde et
  restauration, 60 s pour liste et aperçu), installateur (2 h), SteamCMD
  (30 min), Wine/Proton, vérifications de version et lancement Steam : arrêt du
  groupe de processus (SIGTERM puis SIGKILL), sortie bornée et erreur lisible.
- **Conflits Epic.** Aperçu systématique du manifeste cloud comparé à l'empreinte
  locale de la dernière synchro et aux fichiers actuels ; divergence des deux
  côtés, fichier supprimé, marqueur en attente, corrompu ou absent avec contenu
  différent : les deux versions sont conservées et une résolution explicite est
  demandée. Le marqueur n'est validé qu'après le transfert.
- **Rétention des instantanés.** Réglages `snapshot_keep` (20 par défaut) et
  `snapshot_max_age_days` (30 jours par défaut, 0 = sans limite). La purge ne
  supprime que les instantanés vérifiés ordinaires, garde toujours le dernier
  vérifié, ne touche jamais aux instantanés protégés (avant restauration ou
  importés), altérés ou anciens sans métadonnées, et utilise un plan et une
  corbeille renommée pour restaurer en cas d'interruption. L'espace disque
  utilisé est affiché, avec les mentions protégé et non vérifié.
- **Exports Ludusavi.** Noms temporaires aléatoires créés exclusivement en
  `0600`, publication sans écrasement (suffixes numérotés), nettoyage en cas
  d'erreur.
- **Réseau et DNS rebinding.** Résolveur public filtrant loopback, privé,
  link-local, multicast, documentation et adresses malformées, refus des
  réponses mixtes public/privé, contrôle des redirections, HTTPS obligatoire,
  identifiants et port zéro refusés.

### Tests

- Tests Rust ajoutés pour les mods (les douze scénarios de l'audit), itch.io,
  les timeouts, le réseau, les conflits Epic, la rétention des instantanés et
  les exports Ludusavi concurrents. Tests JavaScript pour les réglages, les
  instantanés, la confirmation des mods et les notes 3.7.1.

### Compatibilité

- Configuration, profils, manifestes de mods et dossiers de sauvegarde 3.7.0
  restent compatibles ; les deux nouveaux réglages ont des valeurs par défaut.

## [3.7.0] - 2026-12-22

Version de stabilisation : aucune nouvelle fonctionnalité visible, priorité à
la préservation des sauvegardes, à la récupération et à la sécurité.

### Corrigé

- **Restauration d'instantané atomique.** Le dossier cible est échangé par
  renommage avec un dossier préparé, avec remise en état si le remplacement
  échoue ; le dossier temporaire est nettoyé et aucun résidu `.quark-restore-*`
  ne reste après une restauration réussie (si la suppression de la sauvegarde
  échoue, elle est journalisée et la copie est conservée).
- **Synchros et restaurations sérialisées.** Un verrou commun empêche une
  synchro et une restauration d'écrire le même dossier de sauvegarde en même
  temps.
- **Instantané GOG avant téléchargement.** GOG crée désormais un instantané
  local avant toute synchro pouvant télécharger (manuelle, de fond, après
  installation et avant lancement), avec journal et DTO. Un échec d'instantané
  annule la synchro depuis le correctif post-publication sur `main`.
- **Installations interrompues.** `recover_interrupted_installs` est appelé au
  démarrage de l'application : un jeu resté « Installation… » après un crash
  redevient installé s'il est complet, sinon téléchargeable.
- **Secrets API.** `save()` propage maintenant une erreur si `credentials.json`
  ne peut pas être écrit ; une migration ne vide les champs en mémoire qu'après
  une écriture réussie et un fichier corrompu n'est plus écrasé.
- **Script avant lancement.** La sortie est récupérée sans attendre un
  descendant qui garde les tubes ouverts et le groupe résiduel des scripts est
  arrêté ; l'installateur n'attend ses lecteurs que 300 ms avant de les
  détacher. Aucun des deux ne bloque plus le lancement.
- **PID Ludusavi obsolète.** L'ancien `game.pid` est supprimé avant chaque
  lancement enveloppé pour ne jamais viser un ancien groupe de processus.
- **Migrations.** La migration `save_root` est idempotente ; la sauvegarde avant
  migration d'héritage porte un nom unique, des droits `0600` et la migration
  n'est pas validée si la copie échoue.
- **Profils.** Somme des sessions saturante, lecture bornée refusant les
  périphériques, écriture atomique et privée du profil et du paquet, export
  filtrant les variables d'environnement sensibles (`TOKEN`, `SECRET`,
  `PASSWORD`, `API_KEY`, `AUTH`, `CREDENTIAL`).
- **Mise à jour.** L'hôte de téléchargement exige HTTPS sans identifiants ni
  port personnalisé ; le rollback renomme la sauvegarde directement sans
  supprimer d'abord la cible ; la vérification `--version` est bornée à 10 s.
- **Métadonnées et caches.** Registre Epic illisible refusé au lieu d'être
  remplacé, écriture sérialisée avec temporaire unique et `fsync` ; manifeste
  `goggame-<id>.info` atomique ; cache d'extensions avec temporaire unique ;
  `patch_game_raw` refuse de changer l'identifiant du jeu.
- **Divers.** `open_url` récolte `xdg-open` ; CSP avec `object-src 'none'`,
  `base-uri 'self'`, `frame-ancestors 'none'` et `form-action 'none'`.

### Sécurité

- **Validation des URL publiques.** Normalisation du point final, refus des noms
  à un seul label et des suffixes locaux (`.local`, `.lan`, `.internal`,
  `.home`, `.home.arpa`), refus des plages IPv4/IPv6 multicast, réservées et de
  documentation ; validation des URL de couverture des fournisseurs.
- **Profils sans secrets.** Les variables d'environnement sensibles ne sont
  plus exportées, même si l'utilisateur les avait saisies dans Quark.
- **Cible GOG.** Chemin absolu, canonique et hors cibles sensibles avant
  d'appeler `gogdl`.
- **CSP et permissions.** CSP plus stricte, toujours sans script inline.

### Stabilité

- **Écritures atomiques.** Instantanés restaurés, profils, paquet de migration,
  manifeste GOG, registre Epic et cache d'extensions.
- **Processus enfants.** Arrêt du groupe résiduel et drainage borné des tubes
  pour l'installateur, les scripts avant lancement et les commandes
  fournisseur ; vérification de version tuée après 10 s.
- **Bordures mémoire.** Lecture des profils limitée à un fichier régulier de
  taille plafonnée ; sommes de sessions sans débordement.

### Compatibilité

- Les formats de configuration, de bibliothèque, de profil, d'instantané et
  de cache existants restent lisibles ; aucune migration destructive n'est
  ajoutée. Le champ hérité `save_backup_dir` est vidé après reprise.
- Les migrations et l'export de profil 3.6.x se réimportent sans perte de
  statut, de temps de jeu ou de réglages.

### Performances

- Aucune optimisation de performance dédiée dans cette version. Les garde-fous
  ajoutés (bornes de lecture, drainage des tubes, délai de vérification) ne
  modifient pas le chemin nominal.

### Correctifs post-publication (branche `main`, absents du tag `v3.7.0`)

- `read_limited` utilise un tampon partagé plafonné à 64 Kio au lieu d'envoyer
  une copie complète à chaque lecture (mémoire bornée pour un script bavard).
- Un échec d'instantané GOG annule la synchro.
- La synchro avant lancement attend le verrou de sauvegarde une seconde au plus
  et garde un délai total de 45 s.

### Tests

- Nouveaux tests de régression : restauration sans résidu, verrou de synchro,
  cible GOG, instantané GOG, récupération d'installation, migration des secrets,
  idempotence de `save_root`, débordement et écriture privée des profils,
  variables sensibles, hôte de mise à jour, délai de version, registre Epic,
  PID obsolète, descendants retenant les tubes, couverture locale, cache
  d'extensions, manifeste GOG et identifiant de jeu.

## [3.6.3] - 2026-12-22

### Tests

- **Cloud GOG de bout en bout.** `tests/gog_cloud_e2e.rs` lance le vrai binaire
  `gogdl` (gogdl-quarked 0.1.1) contre un faux serveur GOG local, sans nouvelle
  dépendance, et couvre le premier téléchargement, l'envoi, le conflit, le
  téléchargement seul avant lancement, le délai dépassé et la session expirée.
  Le test est activé par `QUARK_TEST_GOGDL`.
- **Réglages d'un jeu.** Une capture de référence `game-settings` (1360×860)
  montre la modale de réglages du jeu de démonstration sur l'onglet
  **Compatibilité** (Proton, performances et outils).

### Modifié

- **CI.** Le workflow `rust.yml` télécharge la dernière release de
  gogdl-quarked, vérifie son SHA-256 et lance
  `QUARK_TEST_GOGDL=… cargo test --locked gog_cloud`.
- **Fiche de vérification 3.6.3.** `docs/verification/3.6.3/README.md` couvre
  les scénarios a à f du cloud GOG, les contrôles locaux et les contrôles
  manuels restants. `CONTRIBUTING.md` documente le test et l'origine du
  binaire ; `ARCHITECTURE.md` précise que `GOGDL_QUARKED_TEST_ENDPOINTS` est
  réservée aux tests et limitée à la boucle locale ; les six langues de la
  fenêtre Nouveautés annoncent la version 3.6.3.

### Dépendances

- **gogdl-quarked 0.1.1.** `GOGDL_QUARKED_TEST_ENDPOINTS` n'accepte que les
  adresses HTTP de boucle locale (`127.0.0.1`, `localhost`, `[::1]`) et refuse
  toute autre adresse avant toute requête, ainsi que les redirections non
  locales.

## [3.6.2] - 2026-12-21

### Modifié

- **Réglages « En jeu » réunis dans « Valeurs par défaut ».** La page
  **En jeu** disparaît : captures d'écran, notifications et sauvegardes cloud
  rejoignent **Valeurs par défaut** (Game defaults). La recherche des réglages
  et la palette retrouvent ces options dans la même page.
- **Performances et outils dans Compatibilité.** Dans les réglages d'un jeu,
  l'onglet **Performances et outils** est retiré : GameMode, PRIME, PROTON_LOG
  et la synchronisation Wine sont affichés dans l'onglet **Compatibilité**,
  sous le bloc Compatibilité et environnement.
- **Documentation et traductions.** README, wiki, notes de version, metainfo,
  site et les six langues de la fenêtre Nouveautés sont à jour ; un test
  vérifie les deux regroupements et les captures des réglages sont mises à
  jour.

## [3.6.1] - 2026-12-21

### Retiré

- **Vues enregistrées.** Le sélecteur de vues et l'enregistrement des vues de
  la bibliothèque sont retirés : le menu Filtres ne garde que les filtres, et
  `library_views` quitte les réglages. Les configurations 3.6.0 qui contiennent
  encore ce champ restent lisibles.

### Modifié

- **Icône Filtres alignée.** Le bouton Filtres partage la hauteur et l'axe du
  champ de recherche de la bibliothèque, en mode normal comme en mode Deck.
- **Bouton + déplacé.** Le bouton qui ajoute un jeu quitte la barre du haut et
  se place dans la barre du bas de la bibliothèque, entre le tri et le
  regroupement.
- **Documentation et tests.** README, wiki, notes de version et traductions
  sont à jour ; des tests vérifient l'ordre de la barre du bas, l'alignement
  du bouton Filtres et l'absence des vues enregistrées.

## [3.6.0] - 2026-12-20

### Ajouté

- **Vues enregistrées de la bibliothèque.** Le menu Filtres permet
  d'enregistrer une vue nommée avec la recherche, les filtres, le tri et le
  regroupement courants, de l'appliquer ou de la supprimer.
- **Détection des doublons.** Réglages → Disque signale les fiches qui partagent
  un exécutable ou un AppID Steam. La fusion est toujours proposée, jamais
  automatique : elle garde une fiche, reprend installations, tags, notes,
  favoris, temps de jeu, sessions et métadonnées, et ne supprime aucun fichier.
- **Contrôle par site d'extension.** Chaque site d'une extension peut être
  désactivé sans retirer l'extension. Le bouton **Tester** interroge le site et
  affiche la cause d'un échec (DNS/TLS, HTTP, délai, réponse vide, sélecteur
  introuvable).
- **Import local d'extension.** Un manifeste JSON peut être importé depuis un
  fichier local (`file://`), puis actualisé en relisant le fichier. Il passe par
  la même validation qu'une source distante.

### Modifié

- **Flux plus sûrs.** Chaque recherche est bornée à 256 étapes exécutées,
  32 requêtes HTTP et 64 éléments de `foreach` ; le cache mémoire est limité à
  64 entrées de 4 Ko et séparé par extension.
- **Erreurs réseau plus claires.** Les échecs de requête distinguent le délai
  dépassé, la connexion impossible (DNS ou TLS), les autres erreurs et une
  réponse vide. Le code HTTP est mutualisé entre les drivers et les flux.
- **API des mods resserrée.** Seules les fonctions utilisées par l'interface
  restent publiques dans `src/mods/` ; le reste devient interne au crate.
- **Tests.** Les tests d'extension utilisent une fixture générique (« Exemple »)
  au lieu de l'ancien site intégré, et des tests couvrent les budgets de flux,
  l'isolation du cache, les sites désactivés, l'import local, les doublons, la
  fusion et les vues enregistrées.

## [3.5.1] - 2026-12-20

### Corrigé

- **Sélecteur du préfixe.** Dans les réglages d'un jeu, le bouton de choix du
  préfixe ouvre maintenant le même dialogue système que celui du choix de
  l'exécutable (`rfd`). Annuler ne change rien et « Automatique » vide toujours
  le champ. La commande `pick_prefix_folder` est retirée : `pick_folder` sert
  aux deux usages.

### Modifié

- **Dépendances.** Le plugin `tauri-plugin-dialog`, utilisé uniquement par
  l'ancien sélecteur de préfixe, est retiré de `quark-tauri/Cargo.toml`,
  `main.rs`, `build.rs` et des capacités. `quark-tauri/Cargo.lock` et
  `flatpak/cargo-sources.json` sont régénérés.

## [3.5.0] - 2026-12-19

### Ajouté

- **Recherche de sites déclarative.** Trois drivers génériques remplacent les
  drivers intégrés : `json` (chemins de champs et `lines.prefix`), `html`
  (sélecteurs de liens, titres, détails et couvertures) et `flow` (étapes
  déclaratives `request`, `extract`, `find_urls`, `foreach`, `if`, `repeat`,
  `set`, `unset`, `fail`, cache mémoire par site et hôte, plafonds 64 étapes,
  profondeur 6, regex 512 et 8 entrées de cache).
- **Options génériques.** 16 en-têtes autorisés (dont `sec-ch-ua*`,
  `sec-fetch-*`, `cache-control`, `pragma`), `blocked`, `dedupe` (activé par
  défaut), `format: "bytes"`, `relevance {mode, aliases}`, `allowStatus` et
  `optional`.
- **Recette 3.4.2.** `docs/verification/3.4.2/README.md` documente les contrôles
  de la release publiée (sommes, signatures, `--version`, lancement `--demo`)
  et les contrôles manuels restants (comptes Epic/GOG, conflit cloud, succès et
  temps de jeu GOG, session graphique réelle).

### Modifié

- **Extension officielle 2.0.0.** Le manifeste, le README et le site de
  l'extension décrivent les drivers génériques et exigent Quark 3.5.0 ;
  l'extension 1.2.0 reste dans l'historique Git pour Quark 3.4.x.
- **Captures portables.** La comparaison des captures utilise des blocs de
  24 px (moyenne RGB, tolérance 24, zéro bloc autorisé, écart moyen ≤ 1,5) ;
  `UI_SHOT_ENGINE=pixel` conserve l'ancienne comparaison exacte. Les affiches de
  démo sont dessinées sur un canvas avec la police Archivo embarquée et la
  référence `store.png` est régénérée. Les 11 écrans passent à 0 bloc au-delà de
  24 (écart maximal 17,6, moyenne maximale 0,80).
- **Modules découpés.** `src/mods.rs` devient `src/mods/` (10 fichiers),
  `src/game_search.rs` devient `src/game_search/` (6 fichiers), et
  `quark-tauri/src/providers.rs`, `features.rs` et `extras.rs` deviennent des
  répertoires de sous-modules thématiques. L'API publique et les commandes
  Tauri sont inchangées.
- **Documentation.** Le README reçoit un sommaire et perd les anciennes sections
  « What's new » ; la page d'accueil du wiki est allégée de la même manière,
  `wiki/Library-and-Views.md`, `docs/extensions/*` et `flatpak/README.md` sont
  mis à jour.

### Supprimé

- **Drivers de sites intégrés.** AstralGames, AnkerGames, GameBounty, Kryoto,
  Online-Fix, scene.cat et ZeiGames ne sont plus codés dans le lanceur ; leur
  logique vit dans l'extension officielle.

### Corrigé

- **Affiches de démo.** Les lettres des affiches ne dépendent plus du rendu SVG
  texte de WebKitGTK (lettres absentes sous WebKitGTK 2.52 avec le nouveau
  canvas Archivo).

## [3.4.2] - 2026-12-19

### Corrigé

- **Recherche AstralGames.** Le driver relit l'identifiant de l'action Next.js
  dans les chunks JavaScript de la page de recherche, le garde en cache et
  réessaie une fois sur 404. Les requêtes portent des en-têtes de navigateur
  (User-Agent, Accept-Language, Origin, Referer) et gardent le timeout et la
  validation d'URL existants. Le format des résultats ne change pas.

## [3.4.1] - 2026-12-18

### Ajouté

- **Recette Flatpak source.** Dépôt prêt pour Flathub : manifeste de
  compilation depuis la source avec GNOME 51 et Rust stable, sources Cargo hors
  ligne, fiche du magasin avec cinq captures anglaises ré-épinglées, contrôle
  local `tools/check-flatpak.sh` et workflow GitHub Actions `flatpak` (build et
  quatre lints). Aucune demande Flathub n'est soumise.
- **Paquet AUR.** Recette `quark-bin` prête dans `packaging/aur/quark-bin/`,
  avec `.SRCINFO`, sommes SHA-256 et outil de mise à jour. Le paquet n'est pas
  publié sur l'AUR.
- **Garde-fou visuel.** Captures de référence de l'interface et workflow
  `visual` pour comparer les écrans clés ; budget de performance ajusté à
  450 Mo de mémoire au repos pour correspondre à la base CI.

### Modifié

- **Code Rust.** `quark-tauri/src/main.rs` et `src/config.rs` sont découpés en
  modules par rôle, sans renommer les commandes publiques.
- **Documentation.** README nettoyé (plus de doublons de la 3.3.2 dans la
  section 3.4.0) et guide Flatpak mis à jour.

### Corrigé

- **Fenêtre Nouveautés.** Le texte des six langues annonce la 3.4.1 au lieu de
  la 3.4.0.

### Supprimé

- **Clés de traduction inutilisées.** `x.soon` et `x.soonBody` sont retirées
  des six catalogues.

## [3.4.0] - 2026-12-16

### Ajouté

- **Journal cloud et instantanés restaurables.** L'onglet **Sauvegardes**
  d'un jeu affiche les 100 derniers résultats de synchro Epic/GOG
  (`cloud-sync-journal.json`) et les instantanés locaux
  (`save-conflicts/<jeu>/`). **Restaurer** demande confirmation, crée d'abord un
  instantané de sécurité, puis remplace la sauvegarde locale.
- **Instantanés cloud Epic sans dossier choisi.** Le dossier de sauvegarde est
  résolu via `epicdl`, les sauvegardes externes sont adoptées dans le magasin
  d'instantanés, listées et restaurables. La résolution d'un conflit crée un
  instantané local avant la synchro ; la synchro avant lancement détecte aussi
  les conflits.
- **Recherche de réglages et palette.** Un champ filtre les cartes des
  Réglages et ouvre l'onglet qui contient le résultat ; les réglages d'un jeu
  ont leur propre champ et `Ctrl+K` trouve aussi les onglets de réglages.
- **Bilan de santé au démarrage.** Contrôle hors ligne de la configuration, des
  dossiers, du dossier de sauvegarde, de gogdl, de Ludusavi, des runtimes
  Proton et des préfixes orphelins, avec bandeau, relance et actions de
  réparation guidée.
- **Mises à jour des mods.** Vérification et application pour Thunderstore,
  GameBanana et Nexus. Un mod désactivé reste désactivé, les fichiers
  obsolètes sont retirés sans toucher aux fichiers partagés, les dépendances
  Thunderstore manquantes sont installées et les erreurs partielles sont
  signalées.
- **Import automatique Steam désactivable.** Interrupteur dans **Réglages →
  Boutiques & outils → Steam**, actif par défaut et pris en compte sans
  redémarrage ; un jeu retiré de la bibliothèque n'est pas réimporté.

### Corrigé

- **Instantanés et restauration Epic.** Un jeu Epic sans dossier de sauvegarde
  personnalisé liste et restaure ses instantanés. La restauration refuse les
  dossiers système et personnel, et une source d'instantané ne peut pas
  contenir le magasin.
- **Journal cloud et sauvegardes.** Écritures du journal et des marqueurs
  sérialisées, marqueurs écrits atomiquement, copie de sauvegarde partielle
  nettoyée après un échec.
- **Mises à jour des mods.** Une vérification partielle garde les mises à jour
  trouvées et affiche les erreurs. Un mod désactivé est mis à jour dans sa
  réserve sans écraser un fichier partagé actif.
- **Boutiques et profils.** L'import de profil en mode **Fusionner** garde les
  réglages et variables d'environnement locaux. Déconnecter GOG supprime aussi
  `gogdl-auth.json`. La synchro ne rafraîchit que la boutique choisie, sans
  bloquer l'interface ni remplacer les autres. La désinstallation garde la
  fiche et est refusée pendant une partie. Les DLC possédés sont cochés par
  défaut au premier achat et le choix est mémorisé. Les clés API peuvent être
  effacées.
- **Interface et sécurité.** Le bouton de synchro cloud reste actif pour un jeu
  Epic sans dossier choisi, l'action **Ouvrir le dossier** du bilan de santé
  fonctionne avec une configuration illisible, les cases à cocher ne sont plus
  traitées deux fois, les modales sont accessibles au clavier, les captures
  sont rangées par identifiant et les thèmes d'extension se rafraîchissent.
  Les redirections HTTP sont revalidées, les téléchargements Recomp exigent un
  SHA-256 correspondant, la fusion Epic conserve le chemin d'installation et
  les lectures simultanées de la configuration Epic ne se disputent plus le
  fichier temporaire.
- **Documentation.** Fiches de vérification 3.1.5, 3.2.0, 3.3.0, 3.3.1, 3.3.2
  et 3.4.0 à jour.

## [3.3.2] - 2026-12-15

### Corrigé

- **Synchro cloud Epic.** Le délai avant lancement (45 s) s'applique maintenant
  à tout l'appel, aperçu de conflit compris, et annule epicdl à l'échéance
  (courte grâce d'une seconde). Les synchros manuelles restent plafonnées à
  10 minutes.
- **Temps de jeu GOG.** La lecture interroge d'abord les sessions authentifiées
  du compte (`time_sum`, en minutes), lisibles même avec un profil privé ; la
  page de profil publique reste un repli. La commande de lecture est rétablie
  et la fiche d'un jeu GOG ou Epic installé affiche **Temps de jeu boutique**.
- **CSS personnalisé.** Un test vérifie qu'il n'est ni exporté ni importé par
  un profil ; le wiki signale que le CSS peut charger des images HTTPS.
- **Documentation.** Fiches de vérification 3.1.5, 3.2.0, 3.3.0, 3.3.1 et
  3.3.2 ajoutées, avec les contrôles manuels restants.

## [3.3.1] - 2026-12-14

### Corrigé

- **Sauvegardes planifiées.** Le planificateur tourne aussi quand Quark démarre
  seulement dans la zone de notification. Deux sauvegardes simultanées
  (planifiée et manuelle) passent l'une après l'autre. Une destination placée
  dans un dossier sauvegardé est ignorée avec un avertissement au lieu de se
  copier elle-même.
- **Préfixes orphelins.** Le contrôle de démarrage lit seulement le nom et
  l'âge des dossiers, sans calculer leur taille : les tailles restent dans
  l'onglet Disque, à la demande. La suppression refuse un dossier qui ne
  ressemble pas à un préfixe Wine.
- **Métadonnées étendues.** Les descriptions sont limitées à 2 000 caractères
  et les images à des URL HTTPS de 2 048 caractères au plus.
- **Recommandations.** Seuls les jeux déjà joués sont proposés.
- **Documentation.** Le guide des extensions décrit les fournisseurs de
  métadonnées et la page Réglages du wiki couvre le CSS personnalisé, les
  sauvegardes planifiées et le nettoyage des orphelins.

## [3.3.0] - 2026-12-14

### Ajouté

- **Fournisseurs de métadonnées.** Une extension peut déclarer des
  fournisseurs d'images, de descriptions ou de notes, avec les mêmes lecteurs
  JSON et HTML que la recherche. La fiche d'un jeu affiche les résultats dans
  « Métadonnées étendues », avec les liens vers la source et un bouton
  d'actualisation. Le nombre de fournisseurs apparaît dans la carte de
  l'extension.
- **CSS personnalisé.** Un champ dans **Réglages → Général** applique jusqu'à
  64 Ko de règles CSS après les styles de Quark. Les boutons Appliquer et
  Réinitialiser enregistrent le changement immédiatement.
- **Recommandations locales.** La fiche d'un jeu propose jusqu'à quatre jeux
  proches, calculés sans réseau à partir des genres, des tags, du développeur
  et des sessions jouées à la même période.
- **Nettoyage des préfixes orphelins.** Quark repère les préfixes inutilisés et
  leur âge. Au démarrage, les préfixes de 30 jours et plus ouvrent une fenêtre
  de confirmation qui liste les chemins et l'espace récupérable. L'onglet
  Disque permet aussi de nettoyer les anciens ou un préfixe précis. Rien n'est
  supprimé sans confirmation.

### Corrigé

- **Onglet Disque.** Les lignes d'entretien ont une mise en page lisible et le
  bouton Analyser reste utilisable après chaque analyse.

## [3.2.0] - 2026-12-14

### Ajouté

- **Sauvegardes planifiées.** Un réglage dans l'onglet Sauvegardes copie
  quotidiennement ou chaque semaine les sauvegardes des jeux, les préfixes ou
  les deux vers un dossier choisi. Quark garde les dernières copies et supprime
  les plus anciennes. Le bouton « Sauvegarder maintenant » lance une copie
  immédiate.
- **Manettes non-Xbox.** Quark reconnaît la famille d'une manette (Xbox,
  PlayStation, Nintendo ou générique), affiche son nom et adapte les icônes des
  boutons. Sur une manette Nintendo, le bouton de droite valide et celui du bas
  revient en arrière.
- **Mode console et Big Picture.** Le mode console ouvre directement
  l'interface Big Picture : dernier jeu, reprises récentes, tuiles de
  navigation et horloge. Toute la navigation se fait à la manette, y compris
  les réglages, les listes et la recherche grâce à un clavier virtuel AZERTY.
- **Dépendances système.** L'onglet À propos vérifie la présence de Wine ou
  umu-run, Winetricks, pactl, GStreamer, gamescope, GameMode et MangoHud. Il
  indique la commande d'installation adaptée à la distribution et permet de la
  copier. Un bandeau prévient quand une dépendance essentielle manque.

### Corrigé

- **Navigation à la manette dans la recherche.** Le focus ne reste plus bloqué
  sur la barre de recherche : il descend dans la liste et remonte au champ.
- **Rendu des cartes Sauvegardes.** Le pied des réglages d'un jeu ne se colle
  plus au contenu, les chemins longs reviennent à la ligne et la liste des
  dossiers cloud candidats reste lisible.
- **Tests de sauvegarde et de synchronisation cloud.** Des tests couvrent le
  dossier de sauvegarde et la synchro GOG et Epic avec de faux préfixes.

## [3.1.5] - 2026-12-14

### Ajouté

- **Vitesse et temps restant.** La file de téléchargements affiche le débit et
  l'ETA de chaque boutique. Quand l'outil de la boutique ne les publie pas,
  Quark les calcule à partir des octets écrits entre deux relevés.
- **Onglet Sauvegardes dans les réglages d'un jeu.** Il gère les copies
  Ludusavi : sauvegarde immédiate, liste, aperçu, restauration et export. Pour
  un jeu GOG ou Epic, il affiche aussi le dossier cloud, le détecte dans le
  préfixe, accepte un choix manuel et propose les choix de conflit.
- **Debugging.** Désactivé par défaut, ce réglage affiche le détail technique
  des erreurs et garde un journal des erreurs inattendues de l'interface.

### Modifié

- **Boutique plus lisible.** Les jeux gratuits sont masqués, les cartes sont
  plus grandes et la page sépare la une, les tendances et les offres. La section
  « Populaires » devient « Tendances » et affiche plus de jeux.

## [3.1.4] - 2026-12-14

### Ajouté

- **Dossier de sauvegarde cloud.** La fiche d'un jeu GOG ou Epic affiche le
  dossier synchronisé. « Détecter » propose les dossiers du préfixe (dossier
  actuel, dossiers GOG connus, noms proches du titre) ; « Choisir… » ouvre un
  sélecteur. Le choix est mémorisé dans l'installation et utilisé par la
  synchronisation cloud.

## [3.1.3] - 2026-12-14

### Corrigé

- **Synchronisation cloud GOG.** Un jeu GOG sans dossier de sauvegarde choisi
  n'échoue plus avant un lancement ni après une installation. La
  synchronisation est ignorée et le lancement continue.
- **Désinstallation.** « Retirer de la bibliothèque » avec la suppression du
  dossier va au bout quand le dossier a déjà disparu.
- **gogdl.** Seul le binaire Rust `tools/gogdl` est exécuté. Un ancien
  `gogdl.pyz` est supprimé après une installation réussie.

### Interface

- **Illustrations.** Les vignettes de résultats sont plus grandes et la fenêtre
  n'affiche plus deux barres de défilement.

## [3.1.2] - 2026-12-13

### Corrigé

- **Installation GOG.** Quark supprime de nouveau le manifeste gogdl avant une
  installation neuve. Un ancien manifeste faisait sortir gogdl en 0 sans rien
  télécharger (« Nothing to do »), puis l'installation échouait avec « gogdl a
  terminé sans dossier d'installation complet ». Un dossier complet n'est plus
  refusé à cause d'un ancien marqueur `.gogdl-resume`, et Quark retrouve le
  dossier par son état `.gogdl-quarked` même si son nom a changé.
- **Mise à jour GOG.** Le manifeste n'est supprimé que pour une installation
  neuve ou si le dossier enregistré a disparu. Une mise à jour garde la base de
  patch de gogdl et ne retélécharge plus tout le jeu.
- **Dossier GOG.** Les noms publiés avec des niveaux profonds, des composants
  vides, `.` ou des deux-points sont lus comme gogdl les crée.
- **Exécutable GOG.** Les fichiers de `gog-support`, le cache et l'état gogdl ne
  sont plus choisis comme exécutable du jeu.

### Tests

- Parcours complet avec un faux gogdl : installation neuve après un échec,
  reprise avec un ancien manifeste, mise à jour, sortie 0 sans dossier et
  dossier incomplet avec sa raison.
- État gogdl avec ancien marqueur, dossier imbriqué renommé et indice profond.

## [3.1.1] - 2026-12-13

### Corrigé

- **Installation GOG.** Un jeu dont GOG publie un dossier imbriqué
  (`Éditeur/Jeu`) s'installe au bon niveau. Quark ne retient plus le dossier
  parent quand la destination est vide, et n'échoue plus avec « gogdl a terminé
  sans dossier d'installation complet » quand d'autres jeux occupent la
  destination.
- **CI.** `cargo deny` accepte la dépendance Git `epicdl` et ne signale plus de
  dépendance sans version.

### Modifié

- **Journal GOG.** Un échec de résolution écrit `gog-install.log` dans le
  dossier de données : indice publié, dossier attendu, premiers sous-dossiers
  et fin de la sortie gogdl, sans jeton ni mot de passe.
- **Dépendances.** `serde`, `serde_core`, `serde_derive` et `pin-project-lite`
  passent à une version encore publiée sur crates.io.

### Supprimé

- **`achievements.zip`.** L'archive oubliée à la racine est retirée ; un zip à
  la racine est désormais ignoré.

### Tests

- Dossiers GOG imbriqués, indice parent absent, indices invalides (`..`,
  absolu, `\`, vide, plus de quatre niveaux), marqueurs de reprise et dossier
  d'état `.gogdl-quarked`.

## [3.1.0] - 2026-12-13

### Ajouté

- **Réparation Epic et GOG.** Depuis Ma bibliothèque, un jeu installé peut être
  vérifié : Quark télécharge uniquement les fichiers manquants ou corrompus.
  La réparation passe par la file existante, avec annulation et progression.
- **Langue GOG.** La fiche d'installation liste les langues publiées par GOG et
  propose celle de l'interface par défaut. Le choix est enregistré et repris
  par les mises à jour et les réparations.
- **DLC GOG.** Les DLC possédés sont listés avec leur taille. Tout ou aucun
  peut être sélectionné ; la sélection est aussi reprise par les mises à jour et
  les réparations.
- **Paquet Debian.** La release publie un `.deb` qui installe `/usr/bin/quark`,
  son entrée de menu et ses dépendances.
- **Flatpak.** Un manifeste et un bundle Flatpak sont publiés ; les réglages
  restent dans `~/.var/app/io.github.matheotaku4.quark/`.

### Modifié

- **Mise à jour intégrée.** Elle est désactivée pour le `.deb` et le Flatpak :
  l'interface renvoie vers la release ou le gestionnaire de paquets pour ne pas
  remplacer un fichier géré par le système.

## [3.0.2] - 2026-12-13

### Corrigé

- **Téléchargement GOG.** Quark ne prend plus `.gogdl-download-cache` pour une
  reprise interrompue. Une installation réussie n'échoue plus avec « gogdl a
  terminé sans dossier d'installation complet ».
- **Dossier GOG imbriqué.** Un jeu installé dans `Pack/Jeu` est retrouvé même
  quand d'autres jeux occupent le dossier de destination.
- **Désinstallation.** La fiche du jeu disparaît de la bibliothèque dès la
  désinstallation, sans redémarrage. La sélection et les jeux marqués sont
  nettoyés.

## [3.0.1] - 2026-12-13

### Ajouté

- **Onglet Téléchargements.** La file a sa page à droite de Bibliothèque, avec
  l'état de chaque téléchargement. La barre du haut n'a plus de doublon avec
  l'icône des mises à jour.

### Modifié

- **Progression en direct.** La file et sa page suivent les événements de
  téléchargement sans rouvrir la fenêtre.
- **Réglages d'un jeu.** Les onglets Images et Réglages globaux sont retirés :
  ces deux menus gardent leur propre fenêtre, désormais alignée sur le même
  thème (disposition à deux colonnes et icônes identiques).

### Corrigé

- **Installation GOG.** gogdl 1.x n'écrit pas `goggame-<id>.info` : Quark
  accepte désormais le dossier créé après une sortie réussie, puis écrit le
  manifeste qui manque pour les mises à jour et la détection d'une installation
  existante.
- **Taille GOG.** La taille affichée avant l'installation prend `install_size`,
  sinon la plus grande valeur du bloc `size`. Les dépôts ne sont plus
  additionnés et les tailles de fichiers isolés qui donnaient « 203 B » ou
  « 44 B » sont ignorées.
- **Désinstallation Epic.** La fiche du jeu est aussi retirée de la
  bibliothèque Quark, pas seulement son dossier.

## [3.0.0] - 2026-12-13

### Ajouté

- **Réglages unifiés.** La fiche d'un jeu devient le point d'entrée de tous les
  réglages : jeu, images, MangoHud et valeurs globales. La recherche de
  réglages a été retirée au profit de cette navigation par onglets.
- **MangoHud personnalisable.** Un onglet dédié propose préréglages, position,
  police, opacité, touche d'affichage, limite de FPS, couleurs et indicateurs
  GPU/CPU/batterie/réseau, avec aperçu de `MANGOHUD_CONFIG`.
- **Synchronisation Wine multi-backend.** ESYNC, FSYNC et NTSYNC sont trois
  interrupteurs indépendants ; plusieurs, un seul ou aucun peuvent être actifs.
- **File de téléchargements.** Installations et mises à jour passent par une
  file persistante : une seule à la fois, pause, reprise, priorités et reprise
  après redémarrage.
- **Mises à jour des jeux Epic et GOG.** Quark compare les builds installés et
  publiés, affiche « Mettre à jour » à la place de « Jouer » et réinstalle via
  l'outil de la boutique.
- **Fiche Steam proposée à l'installation.** Pour un jeu Epic ou GOG, Quark
  cherche la meilleure fiche Steam, affiche les candidats avec leur vignette et
  applique les images choisies avant l'ajout à la bibliothèque.
- **Choix d'une ancienne sauvegarde.** Après l'ajout d'un jeu déjà joué, les
  sauvegardes Ludusavi récentes sont proposées à la restauration.
- **Conflits de sauvegarde cloud.** Un dialogue permet de garder le local, le
  cloud ou les deux ; un instantané local est créé avant toute résolution.
- **Mode Big Picture enrichi.** Le menu manette donne accès aux boutiques, aux
  téléchargements, aux mises à jour et aux réglages, toujours au pad.

### Modifié

- **Epic passe à `epicdl-quarked`.** Legendary, son zipapp Python et son
  interpréteur ne sont plus nécessaires : bibliothèque, installation, mise à
  jour, lancement, sauvegardes cloud, succès, temps de jeu et overlay EOS sont
  assurés par le client Rust intégré. La session `user.json` existante est
  importée sans nouvelle connexion, et les installations Legendary déjà
  présentes sont adoptées.
- **GOG passe à `gogdl-quarked`.** Le zipapp Python est remplacé par le binaire
  Rust statique publié par le projet Quark ; les anciennes installations
  `gogdl.pyz` restent reconnues.
- **Un seul téléchargement natif à la fois.** La limite de trois installations
  simultanées est remplacée par la file de l'interface.

## [2.9.0] - 2026-12-12

### Ajouté

- **Galerie de captures.** La fiche d'un jeu reçoit un onglet **Captures** qui
  liste les images enregistrées avec F12, 24 par page. Chaque capture s'ouvre
  dans le lecteur d'images ou se supprime après confirmation. Une nouvelle
  capture apparaît sans changer d'onglet.
- **Démarrage à la connexion.** Réglages → Zone de notification propose
  d'ouvrir Quark à la connexion avec l'icône seule. L'entrée XDG Autostart
  lance `quark --tray` : aucune fenêtre et aucune WebView ne sont créées avant
  le premier clic, et les jeux récents restent dans le menu de l'icône.
- **Préréglages gamescope.** Les réglages d'un jeu proposent Deck 1280×800,
  40 Hz, 90 Hz, HDR et VRR. HDR et VRR sont aussi des options séparées et des
  valeurs par défaut pour les nouveaux jeux.
- **Budget de performance.** Un test dédié mesure la première image, l'ouverture
  d'une fiche, la mémoire au repos et le nombre de lignes rendues. Il tourne en
  CI sous Xvfb et échoue au-delà des seuils.

### Modifié

- **Liste virtuelle.** Au-delà de 300 jeux, la liste ne rend que les lignes
  visibles. Une bibliothèque de 600 jeux garde une interface légère.
- **Onglet Captures migré.** Les fiches et les onglets par défaut qui
  utilisaient encore la liste complète de la 2.8 reçoivent l'onglet une seule
  fois ; un retrait manuel reste respecté.

## [2.8.0] - 2026-12-11

### Corrigé

- **Réouverture depuis la zone de notification.** Fermer Quark dans la zone de
  notification détruit la fenêtre pour libérer la WebView. Le clic gauche sur
  l'icône et **Ouvrir Quark** la reconstruisent maintenant avec le même code
  qu'au démarrage ; un second lancement de Quark affiche aussi la fenêtre déjà
  ouverte.
- **Temps de jeu Steam.** Quark lit le temps de jeu et le dernier lancement que
  Steam écrit dans `userdata/<compte>/config/localconfig.vdf`, sans compte ni
  clé Web API. L'import remplit les jeux à 0 h et le démarrage recopie le total
  local sans jamais réduire le temps déjà suivi.
- **Images Steam à l'import.** Chaque jeu importé reçoit sa couverture, sa
  bannière, son logo et son icône depuis son AppID. Les fiches sont enregistrées
  et affichées une par une, et les images choisies à la main restent intactes.

### Supprimé

- **Coins arrondis.** L'option expérimentale, la fenêtre transparente,
  `--no-rounded` et `QUARK_NO_ROUNDING` sont retirés. La fenêtre reste opaque et
  carrée sur tous les bureaux ; une ancienne clé `rounded_corners` est ignorée.

## [2.7.0] - 2026-12-11

### Ajouté

- **Contrôle avant lancement.** Un jeu local est vérifié avant de démarrer :
  exécutable, dossier de sauvegarde, préfixe Proton et présence dans Steam. Un
  échec bloquant affiche la cause au lieu de lancer un processus condamné.
- **Aide après échec.** Quand un lancement échoue, ou quand un jeu s'arrête en
  moins de 20 secondes, une seule fenêtre propose le journal, la vérification
  du jeu, le gestionnaire Proton et ProtonDB.
- **Sauvegardes sans regret.** Restaurer une sauvegarde crée d'abord un
  instantané des fichiers actuels ; si l'instantané échoue, la restauration est
  annulée. Chaque sauvegarde peut aussi être exportée en ZIP vers un dossier
  choisi, par écriture temporaire puis renommage.
- **Steam complet.** Les jeux Steam importés comptent désormais leur temps de
  jeu et leurs sessions dans Quark, y compris depuis `quark launch`. Le suivi
  lit `SteamAppId` dans `/proc` et ne demande ni compte ni clé Web API. Une
  sauvegarde de fin de session est créée avec le préfixe `compatdata`.
- **Résumé de sauvegarde.** Une option, désactivée par défaut, affiche le nom,
  la taille et la date de la sauvegarde en notification de fin de session.
- **Images automatiques.** À l'ajout d'un jeu, Quark télécharge ses images et
  ferme la fenêtre en une étape, sans écran « Suivant puis images ». Au
  démarrage, après un import Steam et après un scan, les fiches sans image sont
  complétées. Le sélecteur propose jusqu'à 30 images (8 par type).
- **Coins arrondis.** Une option expérimentale, désactivée par défaut, crée une
  fenêtre transparente et arrondit les angles sous Wayland, KWin et NVIDIA.
  Elle demande un redémarrage et se désactive avec `--no-rounded` ou
  `QUARK_NO_ROUNDING=1`.
- **Succès locaux complets.** Les paquets `achievements.ini` et Goldberg
  (`achievements.json`, icônes `icon`/`icongray`) sont lus, les images sont
  copiées dans le cache affiché et l'état enregistré par l'émulateur
  (Goldberg, GSE, CODEX, RUNE) marque les succès réellement terminés.

## [2.6.1] - 2026-12-11

### Ajouté

- **Import Steam local.** Réglages → Boutiques & outils → Steam importe les
  jeux réellement installés, lus dans `libraryfolders.vdf` et les
  `appmanifest_*.acf`. Aucun compte ni clé Web API n'est demandé. Le lancement
  passe uniquement par `steam://launch/APPID`, y compris depuis `quark launch`.
- **Migration et diagnostic en un clic.** Réglages → Sauvegardes exporte un
  `.quarkbundle` contenant le profil portable et un rapport de diagnostic
  expurgé, puis l'importe sur l'autre machine en une action. Le diagnostic
  seul s'exporte aussi en un clic depuis **À propos**.

### Modifié

- **Sélection multiple au clic droit.** Un clic droit dans une sélection
  `Ctrl`/`Cmd`-clic la conserve et propose de retirer tous les jeux marqués.
  Hors sélection, il revient au jeu survolé.
- **Fichiers Steam protégés.** Retirer un jeu importé ne propose pas de
  supprimer son dossier : Steam garde la main sur ses fichiers et ses mises à
  jour.

### Supprimé

- **Vues enregistrées.** Le menu, les réglages `saved_views` et les vues de
  départ sont retirés. Les anciennes configurations restent lisibles ; les
  champs inconnus sont ignorés.
- **Clé Web API Steam et SteamID64.** Ils ne sont plus lus, écrits, exportés ni
  affichés. `credentials.json` peut encore contenir les anciens champs :
  ils sont ignorés et effacés dès la première lecture du fichier.

## [2.6.0] - 2026-12-11

### Ajouté

- **Restauration guidée des sauvegardes.** Réglages → Sauvegardes liste les
  sauvegardes Ludusavi d'un jeu avec leur date et leur taille. Un aperçu montre
  les fichiers concernés, puis la restauration demande confirmation. La
  commande utilise `restore --backup` avec l'identifiant choisi.
- **Mods complets.** L'onglet Mods installe les archives Thunderstore,
  GameBanana et Nexus Mods, avec les dépendances Thunderstore. La liste des
  mods installés permet de les activer, de les désactiver sans supprimer leurs
  fichiers, de les désinstaller et de repérer les fichiers fournis par
  plusieurs mods. Un mod désactivé est déplacé sous `.quark-mods/disabled/`.
- **Quark Wrapped.** Les statistiques ouvrent un bilan annuel : temps de jeu,
  sessions, jeux, jours joués, meilleure série, top 5, genre favori, meilleur
  jour, plus longue session et barres mensuelles. L'année est choisie dans
  l'écran et tout reste local.
- **Winetricks.** Le gestionnaire Proton propose des verbes courants et un
  verbe personnalisé sur le préfixe d'un jeu. Quark utilise le Wine du runtime
  Proton du jeu, sinon le Wine du système, et refuse un verbe qui ressemble à
  une option.

### Modifié

- **Restauration Ludusavi.** L'aperçu ne passe pas `--force` ; seule la
  restauration confirmée l'ajoute, avec `--no-cloud-sync`.
- **Téléchargement des mods.** GameBanana et Nexus passent par le même chemin
  d'installation que Thunderstore au lieu de laisser une archive dans le
  dossier du jeu.
- **Manifestes de mods.** Le champ `enabled` est ajouté ; un manifeste écrit
  avant 2.6.0 reste actif.

### Sécurité

- **Verbes Winetricks validés.** Un verbe est limité à 64 caractères, sans
  espace ni tiret initial ; huit verbes au maximum par opération. Quark ne
  télécharge pas Winetricks lui-même.
- **Fichiers désactivés confinés.** Un chemin de manifeste ne peut pas sortir
  du dossier du jeu ni traverser un lien symbolique. Une archive de mod ne peut
  pas écrire dans `.quark-mods`, et chaque redirection de téléchargement est
  validée avant d'être suivie.

### Tests

- Lecture des sauvegardes JSON, ordre des arguments de restauration et aperçu
  sans `--force`, activation puis réactivation d'un mod, désinstallation,
  agrégation du Wrapped, validation des verbes Winetricks et journal d'un faux
  Winetricks.

## [2.5.2] - 2026-12-11

### Sécurité

- **Import de profil filtré.** Un profil reçu d'un tiers ne peut plus ajouter de
  script avant lancement, de wrapper ni de variable d'environnement dangereuse
  (`LD_PRELOAD`, `PATH`, `BASH_ENV`, `PYTHONPATH`, `NODE_OPTIONS`…). Les valeurs
  locales restent en place et le dialogue d'import indique le nombre de réglages
  ignorés.
- **Script avant lancement borné.** Il tourne dans son propre groupe de
  processus avec un délai maximal de 15 s ; au-delà, Quark arrête le groupe et
  lance le jeu. La sortie standard et d'erreur est bornée et reprise dans
  `session.log`.

### Corrigé

- **Paramètres Epic au lancement.** Legendary fournit les paramètres
  d'authentification éphémères aux jeux Epic. Un échec n'empêche pas la partie et
  le jeton n'apparaît jamais dans un journal ou un message.
- **`quark launch` aligné sur l'interface.** La commande passe par le même code :
  préfixe Epic, synchronisation cloud, Ludusavi, script avant lancement et
  paramètres Epic.
- **Message Proton.** Sans Proton géré, Quark invite à ouvrir le gestionnaire
  Proton au lieu de citer Steam et `compatibilitytools.d`.
- **Manifeste Ludusavi.** Son absence est signalée une fois et écrite dans le
  journal, au lieu de laisser une sauvegarde silencieusement vide.
- **Adresses d'images.** Seul le HTTPS public est accepté pour les illustrations
  personnalisées ; `http://`, localhost et les adresses privées sont refusés.

### Modifié

- **Traductions Rust.** Les clés inutilisées des catalogues embarqués sont
  supprimées ; un test vérifie que chaque clé traduite est utilisée et que les six
  catalogues ont le même ensemble de clés.

### Tests

- Import de profil malveillant en fusion et en remplacement, délai et sortie du
  script avant lancement, paramètres Epic et masquage du jeton, manifeste
  Ludusavi absent, adresses d'images et cohérence des catalogues.

## [2.5.1] - 2026-12-11

### Ajouté

- **Script avant lancement.** Un champ par jeu, avec les raccourcis
  « Clavier US (QWERTY) » et « Clavier FR (AZERTY) » qui écrivent
  `setxkbmap us` et `setxkbmap fr`. Le script tourne dans le dossier du jeu ;
  un échec est écrit dans le journal sans bloquer le lancement. Un défaut
  global existe dans les réglages.
- **Succès depuis un fichier local.** Si le dossier du jeu contient
  `achievements/achievements.ini`, Quark lit les noms, descriptions,
  pourcentages, états débloqués et images `_locked`, même sans boutique
  connectée. Ce fichier est prioritaire sur la source en ligne.

## [2.5.0] - 2026-12-10

### Ajouté

- **Mise à jour Proton au démarrage.** Un réglage dans Général active ou coupe
  le téléchargement automatique des builds CachyOS et GE-Proton.
- **Profil portable.** « Exporter le profil » et « Importer un profil » dans
  Sauvegardes : réglages portables, vues, profils de lancement et données des
  jeux (statut, notes, favoris, étiquettes, temps de jeu, sessions). Fusion ou
  remplacement, catégories au choix, correspondance par identifiant de
  boutique. Aucun secret n'est écrit.
- **Bandeau hors ligne.** Un bandeau global « Hors ligne » explique l'état,
  propose « Réessayer » et recharge les panneaux au retour du réseau.
- **Diagnostic.** Panneau dans À propos et `quark --doctor --json` : version,
  session, GPU et pilote, outils, runtimes Proton et état des fournisseurs.
  Le rapport se copie ou s'enregistre ; les chemins sont ramenés sous `~` et
  aucun secret n'est inclus.

### Corrigé

- **Titres Unicode.** La coupe des suffixes d'édition ne passe plus au milieu
  d'un caractère.
- **Traductions.** Les restes anglais « Quit Quark », « Resident memory » et
  « Uninstall » sont corrigés en espagnol, allemand, portugais et russe.
- **Espace disque.** Une installation de boutique est refusée avant le
  téléchargement quand l'espace libre est insuffisant.
- **Fermeture avec une partie ou un installateur.** La croix ouvre le dialogue
  de confirmation, et un installateur reçoit `SIGTERM` puis `SIGKILL` après
  cinq secondes de grâce.

### Qualité

- **MSRV 1.89** déclarée et vérifiée par un job CI dédié.
- **Fuzzing** des parseurs artwork, tar, ELF et chemins zip, avec job nocturne.
- **Audit `unsafe`** documenté et test d'intégration des flux critiques.

### Tests

- Réglage Proton, coupe Unicode, restes de traduction, secrets absents de
  `config.json`, espace disque, profil portable, bandeau hors ligne, diagnostic
  expurgé, grâce des installateurs et flux d'export/import sur disque.

## [2.4.17] - 2026-12-10

### Corrigé

- **Liens symboliques des archives Proton.** Les archives CachyOS et GE-Proton
  remplacent les DLL du préfixe par défaut par des liens relatifs vers
  `files/lib/wine/...`. Quark ne les ignore plus : `d3d8.dll`,
  `nvcuda.dll` et les autres DLL sont extraites correctement, donc Proton ne
  s'arrête plus sur `FileNotFoundError` au lancement.
- **Réparation des builds Proton existants.** Au démarrage, Quark recrée les
  liens connus du préfixe par défaut : `d3d8.dll`, `nvcuda.dll`, Internet
  Explorer et ADO/OLE DB. Le gestionnaire Proton signale une installation
  incomplète et propose « Réparer ». « Mettre à jour » retélécharge le build
  complet pour restaurer tous les liens du préfixe.
- **Extraction d'archives plus sûre.** Un fichier ou un dossier de l'archive ne
  peut plus suivre un lien symbolique déjà présent à sa place.

### Sécurité

- **Extraction bornée.** Les archives ZIP, TAR et TAR.XZ sont limitées à
  32 Gio décompressés, 100 000 entrées et 8 Gio compressés. Le TAR temporaire
  d'une archive TAR.XZ est aussi plafonné. Une bombe d'archive ne peut plus
  être extraite sans limite.

### Tests

- **Archives Proton réelles.** GE-Proton11-17 et CachyOS 11.0 sont extraites
  avec leurs 1 610 et 1 589 liens ; `d3d8.dll` et `nvcuda.dll` sont lus depuis
  le préfixe.
- **Réparation.** Un lien absent, un lien cassé et un dossier de préfixe absent
  sont réparés sans retélécharger le build.
- **État des liens.** La version de l'extracteur est enregistrée ; un ancien
  build reste marqué « Mise à jour requise » après la réparation ciblée.
- **Extraction.** Les liens internes, les chaînes de liens, les plafonds de
  taille et le refus des liens sortants sont couverts.

## [2.4.16] - 2026-12-10

### Corrigé

- **Configuration Ludusavi verrouillée.** Deux jeux lancés presque en même
  temps ne peuvent plus s'effacer mutuellement de la configuration Ludusavi :
  les écritures de `config.yaml` sont sérialisées par un verrou de processus,
  tenu de la lecture jusqu'au renommage atomique et libéré avant l'exécution de
  Ludusavi.

### Tests

- **Lancements simultanés.** Seize lancements simultanés conservent tous leur
  entrée, sans doublon, et les chemins de sauvegarde restent des chaînes.

## [2.4.15] - 2026-12-10

### Corrigé

- **Sessions simultanées.** Lancer un deuxième jeu pendant qu'un premier tourne
  ne casse plus la sauvegarde Ludusavi du premier. La configuration conserve
  les entrées valides des autres jeux, plafonnées à 200 entrées, et retire
  seulement les invalides.

### Tests

- **Sessions simultanées.** Deux jeux lancés à la suite restent tous les deux
  dans la configuration ; une entrée valide d'un autre jeu est conservée et
  celle du jeu courant est remplacée.
- **Entrées héritées et plafond.** Les entrées invalides parmi des entrées
  valides disparaissent ; 205 entrées plus le jeu courant donnent 200 entrées.
- **Idempotence.** Deux appels identiques ne modifient pas le fichier et ne
  recréent pas `config.yaml.bak`.
- **Vrai Ludusavi.** `QUARK_TEST_LUDUSAVI` vérifie la sauvegarde en aperçu de
  trois jeux.

## [2.4.14] - 2026-12-10

### Corrigé

- **Configuration Ludusavi invalide.** Quark régénère
  `~/.local/share/quark/ludusavi/config.yaml` à chaque lancement : seuls
  `backup.path`, `restore.path` et une entrée `customGames` pour le jeu lancé
  sont écrits. Les entrées héritées d'avant 2.4.6 (`winePrefix` ou `installDir` en
  chaîne, clé `executables`) ne rendent plus le fichier invalide et
  `ludusavi wrap` ne refuse plus de lancer le jeu. L'ancienne configuration est
  gardée une fois dans `config.yaml.bak`.

### Modifié

- **Erreur de sauvegarde de secours lisible.** Le message reprend les trois
  premières lignes non vides de Ludusavi (400 caractères au plus), donc la ligne
  qui nomme le champ fautif n'est plus perdue. La sortie complète reste dans
  `~/.local/share/quark/ludusavi.log`.
- **Écriture atomique.** La configuration est écrite dans un fichier temporaire
  puis renommée : une coupure ne laisse plus un `config.yaml` tronqué.

### Tests

- **Régénération et schéma.** Tests sur une configuration héritée invalide, un
  fichier vide, un YAML cassé, une racine en liste, des chemins avec espaces et
  accents, et deux appels identiques. Test facultatif avec le vrai Ludusavi via
  `QUARK_TEST_LUDUSAVI`.
- **Lecture des erreurs.** Un faux exécutable écrit quatre lignes : les trois
  premières apparaissent dans le message, la quatrième non.

## [2.4.13] - 2026-12-09

### Corrigé

- **Ludusavi au lancement.** `ludusavi wrap` et `ludusavi backup` reçoivent
  `--try-manifest-update` : quand le manifeste ne peut pas être mis à jour,
  Quark continue sans mise à jour au lieu d'échouer avant de lancer le jeu.
- **Message de sauvegarde de secours.** L'échec indique le statut et la première
  ligne d'erreur de Ludusavi, et la sortie complète est écrite dans
  `~/.local/share/quark/ludusavi.log`.

### Tests

- **Arguments et erreurs Ludusavi.** Vérifie l'ordre de
  `--try-manifest-update`, `--config` et de la sous-commande, et lit la sortie
  d'un faux exécutable en erreur ou en succès.

## [2.4.12] - 2026-12-09

### Corrigé

- **Archives Proton CachyOS et GE-Proton.** Le fichier téléchargé était écrit
  sans extension, donc `unpack` répondait « format d'archive non pris en
  charge ». Le format est maintenant détecté par signature (`tar.xz`, `tar.gz`,
  `zip`, `tar`) quand l'extension manque.

### Ajouté

- **Mise à jour automatique des Proton au démarrage.** Quark vérifie les builds
  installés et installe les nouvelles versions CachyOS/GE-Proton, ainsi qu'un
  build Steam local plus récent. Une notification indique les builds mis à jour
  ou les échecs. La vérification réseau est limitée à 15 s par dépôt.

## [2.4.11] - 2026-12-09

### Corrigé

- **Bouton du gestionnaire Proton.** L'action `proton` manquait dans le routeur
  d'actions de l'interface : le clic sur le verre de vin ne faisait rien. Le
  bouton ouvre maintenant la modale du gestionnaire.
- **Test de non-régression.** L'interface vérifie que l'action `proton` est
  reliée à `protonManagerModal` et que la modale se rend.

## [2.4.10] - 2026-12-09

### Ajouté

- **Gestionnaire Proton.** Le bouton en forme de verre de vin, à gauche du
  changement de vue, installe et supprime quatre builds : Proton, Proton
  Experimental, CachyOS latest et GE-Proton latest. Seuls les builds installés
  ici sont proposés aux jeux.
- **Téléchargements vérifiés.** CachyOS et GE-Proton viennent de leurs releases
  GitHub x86_64 et sont contrôlés par SHA-256. Proton et Proton Experimental
  sont importés de Steam ou téléchargés par SteamCMD quand Steam ne les a pas.
- **Progression et suppression.** L'installation émet `quark://proton-progress`
  et la suppression ne touche pas aux préfixes des jeux.

### Corrigé

- **ProtonFixes au lancement.** Quark transmet désormais un `SteamAppId` et un
  `SteamGameId` numériques à Proton. ProtonFixes ne plante plus sur un préfixe
  dont le chemin ne contient pas d'identifiant Steam.
- **Runtimes limités au gestionnaire.** La détection ne propose plus les Proton
  trouvés dans Steam, Flatpak ou `compatibilitytools.d` ; les runtimes
  anti-triche restent détectés.

### Tests

- Arguments et environnement Proton : `SteamAppId`/`SteamGameId` numériques.
- Canaux Proton, sélection des assets x86_64, noms Steam et extraction `.tar.xz`.
- Interface : les quatre canaux et l'icône du gestionnaire se rendent.

## [2.4.9] - 2026-12-09

### Corrigé

- **Première synchro cloud Epic.** Le préfixe Wine est initialisé avant le
  premier lancement pour télécharger la sauvegarde du cloud et éviter qu'une
  sauvegarde locale neuve l'écrase. Si l'initialisation échoue, une ligne est
  ajoutée à `session.log` et le jeu démarre quand même.

### Tests

- **Conditions d'initialisation du préfixe.** Un test couvre la synchro cloud :
  Epic sans sauvegarde ni `user.reg`, préfixe déjà initialisé, préfixe Proton
  avec `pfx/user.reg`, jeu GOG, sauvegarde personnalisée et synchro désactivée.

## [2.4.8] - 2026-12-08

### Corrigé

- **Premier lancement Epic silencieux.** Sans chemin de sauvegarde et tant que
  le préfixe n'a pas de `user.reg`, la synchro cloud avant lancement est
  ignorée : une ligne va dans `session.log`, sans notice d'erreur. La synchro
  complète reste exécutée après la session.
- **Documentation des sauvegardes alignée.** Le wiki et le guide de vérification
  décrivent uniquement `ludusavi wrap` et le dossier central choisi dans les
  Réglages, plus la restauration manuelle retirée.

### Modifié

- **Commandes Tauri nettoyées.** Les commandes mortes `profile_save`,
  `profile_delete` et `profile_apply` disparaissent de `build.rs` et des
  capacités, ainsi que `get_game`. Le champ `launch_profiles` reste lu pour les
  anciennes configurations. Un test d'interface garde les commandes, `build.rs`
  et `capabilities/default.json` identiques.

## [2.4.7] - 2026-12-08

### Corrigé

- **Overlay Epic au bon moment.** L'overlay EOS s'installe après un jeu Epic
  avec la progression de l'installation, puis s'active au lancement. Un préfixe
  sans `user.reg` est initialisé d'abord ; un échec reste dans le journal de
  session.
- **Synchronisation cloud fiable.** Legendary reçoit le `WINEPREFIX` du jeu.
  Avant un lancement Epic ou GOG, Quark télécharge le cloud sans remonter la
  copie locale, avec un délai de 45 secondes. Les échecs et les conflits GOG
  sont affichés et ne mettent pas à jour l'horodatage.
- **Boutiques.** La taille annoncée est vérifiée avant une installation Epic ou
  GOG, les manifestes GOG imbriqués ou nommés avec le `rootGameId` sont
  reconnus, et un jeu installé se désinstalle depuis le menu contextuel.
- **Mods et logo.** La pagination ne montre plus une source « Tout » vide, Nexus
  ouvre la page du mod pour un téléchargement manuel, et la taille du logo se
  règle avec un curseur et un aperçu.
- **Sauvegardes et ajout.** La commande `backup` de Ludusavi reçoit le titre en
  argument positionnel, et l'installateur Windows déduit un nom vide du fichier.

## [2.4.6] - 2026-12-08

### Ajouté

- **Installation guidée par installateur.** Un `.exe` ou `.msi` s'installe dans
  le préfixe du jeu, avec le runtime affiché et l'exécutable choisi ensuite.
- **Mods paginés.** Filtre par source, recherche locale et pagination par vingt.
  Une clé API Nexus se configure depuis les Réglages ou l'onglet Mods.
- **Résumé des installations de boutique.** Le jeu, le dossier et la taille sont
  affichés avant le téléchargement ; la progression reste sur la carte.

### Corrigé

- **Configuration Ludusavi.** `winePrefix` est écrit comme une liste et les
  champs inconnus sont retirés, ce qui évite le code de sortie 2.
- **Métadonnées RAWG.** Une actualisation remplace les anciennes valeurs et les
  erreurs réelles sont remontées.
- **Ajout automatique.** Les jeux de boutique ajoutés ne reprennent plus
  `WINEDLLOVERRIDES` des réglages par défaut.

## [2.4.5] - 2026-12-08

### Corrigé

- **Overlay Epic accessible.** Une ligne dans Paramètres → Boutiques & outils
  affiche son état et l'installe avec la progression d'un jeu. Il s'active au
  lancement dans le préfixe du jeu.
- **Synchronisation Epic.** Legendary reçoit le `WINEPREFIX` réel et un chemin
  non résolu produit une erreur claire au lieu d'un succès vide.
- **Synchro avant lancement.** Une synchronisation descendante de 45 secondes
  précède un jeu Epic ou GOG ; un échec ne bloque pas la partie.
- **Erreurs et conflits.** Les échecs de synchro de fond sont affichés et un
  conflit gogdl devient une erreur sans nouvel horodatage.

## [2.4.4] - 2026-12-08

### Ajouté

- **Mods GameBanana et Nexus.** Détection des identifiants, téléchargement dans
  le dossier de mods et clé Nexus facultative.
- **Dossier de sauvegarde central.** `save_root` remplace l'historique ;
  `ludusavi wrap` sauvegarde avant et après la session, avec un secours direct.
- **Thèmes d'extension.** Les manifestes peuvent fournir des palettes, affichées
  avec un badge **Extension**.
- **Notes de version GitHub.** La fenêtre de mise à jour rend le HTML publié,
  assaini, avec titres, code, tableaux et images.

## [2.4.3] - 2026-12-07

### Corrigé

- **Suppression de dossier sécurisée.** Les dossiers personnels, système,
  partagés ou contenant un autre jeu sont refusés.
- **Badge « défaut » fiable.** Une valeur héritée devenue différente n'est plus
  présentée comme identique.
- **Traductions et commandes.** Les libellés de variables et de valeurs par
  défaut existent dans les six langues, et sept commandes Tauri inutilisées sont
  retirées.
- **Réinstallation.** Un jeu Epic ou itch.io réinstallé garde son identifiant,
  sa couverture et ses dossiers de sauvegarde.

## [2.4.2] - 2026-12-08

### Ajouté

- **Identifiants complétés automatiquement.** À l'ajout d'un jeu, puis au
  démarrage pour les jeux incomplets, Quark résout les identifiants
  SteamGridDB, RAWG et IGDB encore absents. Chaque source reste indépendante :
  une clé manquante n'empêche pas les autres.
- **Barre HowLongToBeat proportionnelle.** La fiche affiche une barre de 0 à la
  durée completionniste, segmentée en principal, extras et complétion, avec un
  repère pour le temps de jeu réel.
- **Visionneuse d'images intégrée.** Un clic sur une capture l'ouvre dans une
  lightbox interne au lieu du navigateur.
- **Navigation à la souris.** Les boutons précédent et suivant de la souris
  parcourent l'historique des jeux et des vues.
- **Mise à jour détaillée.** La fenêtre de mise à jour montre la version
  actuelle, la dernière version publiée et le résumé des changements GitHub.

### Modifié

- **En-tête de jeu allégé.** Les tags ne sont plus empilés sous le logo ; ils
  restent disponibles dans l'onglet Aperçu.
- **Liste redimensionnable.** La largeur de la liste se règle en faisant
  glisser sa bordure, sans passer par les Réglages.
- **Largeur des vignettes.** Le curseur est déplacé en haut de la grille, avec
  un aperçu immédiat.
- **Recherche d'illustrations.** Choisir une image ne referme plus la liste des
  résultats.
- **Cache d'illustrations.** L'URL locale porte la date de modification du
  fichier : une nouvelle image s'affiche sans redémarrer.
- **Mode notification.** La fermeture vers la zone de notification rend la
  mémoire libre de l'allocateur au système et vide les caches de l'interface.

## [2.4.1] - 2026-12-07

### Ajouté

- **Interface réellement multilingue.** Les libellés historiques des Réglages
  et de la Boutique existent désormais en espagnol, allemand, portugais et
  russe, en plus du français et de l'anglais. Les compteurs dynamiques
  (mods installés, portages, recommandations) passent par le catalogue i18n.
- **Erreurs backend traduites.** Les messages courants du cœur (jeu ou dossier
  introuvable, réglage invalide, échec de sauvegarde, installation, boutique,
  Thunderstore, Steam) sont traduits dans les six langues, avec un repli sur le
  message d'origine.
- **Confirmation avant de quitter.** `Ctrl+Q`, le menu Deck et la zone de
  notification demandent confirmation lorsqu'une partie ou une installation
  tourne, au lieu de tout arrêter sans prévenir.
- **Caches de shaders Mesa et OpenGL.** Les lancements Proton pointent aussi
  `MESA_SHADER_CACHE_DIR` et `__GL_SHADER_DISK_CACHE_PATH` vers le cache géré
  par Quark.
- **Identifiants Steam vérifiés.** La clé Web API et le SteamID64 sont validés
  ensemble avant enregistrement, et les secrets restent dans
  `credentials.json` (0600).
- **Recherche de boutique plus précise.** Le filtre de « Mes jeux » cherche
  dans le fournisseur et l'identifiant produit, plus dans le chemin
  d'installation.

### Corrigé

- **Réglages refusés.** Un réglage invalide ne laisse plus la valeur fautive à
  l'écran : la configuration est rechargée et l'erreur est signalée.
- **Transferts de boutique.** Les boutons Synchroniser et Installer l'outil
  affichent de nouveau leur progression, puis rafraîchissent les comptes.
- **Installations périmées.** Un état « installation en cours » sans tâche
  vivante est présenté comme échec au lieu de bloquer la fiche.
- **Chemins de scan.** Un préfixe Wine jamais créé n'est plus signalé comme
  incomplet.
- **Métadonnées.** La recherche IGDB/RAWG privilégie une égalité de titre et
  lit les sociétés `involved_companies` pour le développeur.
- **Dépendances.** `serde_json` passe en 1.0.157, qui corrige les avis
  RUSTSEC-2026-0649 et RUSTSEC-2026-0650.

## [2.4.0] - 2026-12-06

### Ajouté

- **Installation des portages RecompLauncher.** Le catalogue expose désormais
  les assets Linux et les sommes SHA-256. Un bouton « Installer » télécharge la
  dernière release GitHub, vérifie l'archive, l'extrait dans
  `~/Games/Quark Recomp`, détecte l'exécutable et ajoute le jeu à la
  bibliothèque.
- **Installation des mods Thunderstore.** Les cartes affichent leurs
  dépendances et un bouton « Installer ». L'archive est téléchargée, extraite
  dans le dossier du jeu (`BepInEx/plugins` pour les DLL seules), suivie par un
  manifeste local et une désinstallation propre.
- **Cache RecompLauncher enrichi.** Les fiches gardent l'auteur, les
  fonctionnalités, le genre, les assets et le point d'entrée du jeu. Un ancien
  cache sans ces champs est automatiquement rafraîchi.

### Corrigé

- **Sauvegarde Ludusavi en fin de partie.** Les commandes passent toujours le
  titre après `--` : un titre qui ressemble à une option (`--gui`) ne peut plus
  être interprété par Ludusavi et ouvrir son interface. Le manifeste est
  rafraîchi avec `--try-manifest-update` sans bloquer hors-ligne.

## [2.3.5] - 2026-12-06

### Ajouté

- **Ludusavi au démarrage.** Analyse de tous les jeux et sauvegarde des fichiers
  trouvés, avec progression en temps réel, compteur de fichiers et de jeux.
- **Dossier de sauvegarde dans l'assistant.** Le dossier Ludusavi se choisit au
  premier lancement et reste modifiable dans Réglages → Sauvegardes.
- **Clé API Nexus dans les Réglages.** Champ facultatif visible avec les autres
  sources de métadonnées.
- **Sauvegardes des jeux locaux.** Les jeux ajoutés à la main passent par le
  même pipeline Ludusavi que les jeux de boutique.

### Corrigé

- **ACL Tauri.** `game_mods` et `recomp_catalog` sont déclarés et autorisés.
- **Clés API vidées.** Les champs secrets ne sont plus sérialisés en `null`.
- **Test ACL.** La suite UI compare les appels `invoke` aux commandes et aux
  capabilities.

## [2.3.2] - 2026-12-05

### Ajouté

- **AppImage et mise à jour interne.** Une AppImage x86_64 est publiée avec
  chaque release. Lancée depuis ce fichier, Quark télécharge la nouvelle
  AppImage, vérifie sa somme SHA-256 et sa signature minisign, remplace le
  fichier atomiquement puis redémarre. L'archive `tar.gz` reste disponible.

### Modifié

- **Ajout d'un jeu.** La modale ne garde que le nom, l'exécutable et les
  arguments. Les métadonnées Steam restent appliquées en arrière-plan après le
  choix d'une fiche. Le champ arguments affiche un exemple grisé
  (`Ex. : -windowed -novid`).

### Corrigé

- **Filtre anti-SSRF.** Les adresses IPv6 mappées IPv4 (`::ffff:127.0.0.1`,
  `::ffff:169.254.169.254`…) suivent désormais les règles IPv4 et sont
  refusées.
- **Poids des runtimes Proton.** `numeric_weight` sature au lieu de déborder
  sur un nom de version inhabituel.
- **Extraction itch.io.** Les archives ZIP et TAR sont plafonnées à 32 Gio
  décompressés et 100 000 entrées.
- **Succès GOG.** Le total suit les lignes réellement renvoyées, sans
  troncature de `total_count`.
- **Traduction des compteurs.** `N jeux` est traduit même au milieu d'une
  phrase, par exemple `Bibliothèque : 12 jeux`.
- **Artworks tronqués.** Les en-têtes JPEG et WebP incomplets sont couverts par
  des tests de non-régression.

## [2.3.1] - 2026-12-04

### Ajouté

- **IGDB.** Les jeux non Steam peuvent récupérer couverture, bannière,
  captures, bandes-annonces, genres, développeurs et date de sortie avec un
  Client ID et un secret Twitch/IGDB facultatifs, stockés localement.
- **Identifiants RAWG et IGDB automatiques.** Le titre est normalisé, les
  suffixes d'édition (`GOTY`, `Remastered`, `Deluxe`…) sont ignorés, et la
  meilleure correspondance est enregistrée. Les recherches manuelles restent
  disponibles dans les réglages du jeu.
- **Priorité des médias.** Steam reste prioritaire pour les jeux liés, puis
  IGDB, puis RAWG ; les illustrations combinent SteamGridDB, le CDN Steam,
  IGDB et la couverture RAWG en dernier recours.

### Corrigé

- **Anciennes archives de mise à jour.** Les fichiers `.tar.gz`, `.sha256` et
  `.minisig` du dossier `updates` sont supprimés au démarrage et après une
  mise à jour réussie. L'ancien binaire reste conservé pour le retour arrière.
- **Commande IGDB autorisée.** `game_resolve_igdb` figure désormais dans les
  permissions Tauri générées et dans `capabilities/default.json`.
- **Ajout d'un jeu guidé.** La recherche Steam se lance pendant la saisie du
  nom, une fiche préremplit le titre et les métadonnées, puis `Suivant` ouvre
  l'étape des illustrations et `Ajouter` termine.
- **Jeux récents dans le tray.** Ils sont affichés à plat entre `Ouvrir Quark`
  et `Fermer Quark`, sans sous-menu.
- **Menu contextuel.** La barre de défilement de la liste ne passe plus
  au-dessus du menu lors d'un clic droit.

## [2.3.0] - 2026-12-04

### Ajouté

- **Détection des sauvegardes GOG.** Les préfixes GOG sont lus pour trouver les
  dossiers de sauvegarde, avec mémorisation du choix et chemin manuel en repli.
  La détection exige un préfixe déjà initialisé.
- **Médias et métadonnées RAWG.** Les jeux non Steam peuvent récupérer visuels,
  genres, descriptions et dates de sortie. La clé API reste facultative et
  locale, et l'attribution RAWG est affichée.
- **Installateurs `.exe` et `.msi`.** Ils s'exécutent dans le préfixe du jeu,
  avec journal, annulation et choix de l'exécutable créé. Un `.msi` requiert
  `msiexec.exe` dans le préfixe.
- **Profils de lancement réutilisables.** Arguments, variables d'environnement,
  Proton et options sont enregistrés une fois puis appliqués à un ou plusieurs
  jeux, sans modifier le préfixe ni l'exécutable.
- **Entretien des préfixes et caches.** Les réglages listent les préfixes
  orphelins, les jeux à vérifier et les caches de shaders, avec suppression
  limitée aux dossiers gérés par Quark.
- **Jeux récents dans le tray.** Le menu de clic droit propose jusqu'à cinq jeux
  récents ; le clic gauche continue seulement d'afficher ou masquer Quark.

### Limites connues

- La détection GOG ne fonctionne pas sur un préfixe absent ou non initialisé ;
  le chemin manuel reste disponible.
- RAWG nécessite une clé API personnelle ; sans clé, les jeux non Steam gardent
  leurs visuels locaux.
- Les installateurs `.msi` supposent `msiexec.exe` présent dans le préfixe.

## [2.2.9] - 2026-12-04

### Corrigé

- **Manette en jeu.** Les événements sont ignorés quand Quark n'a pas le focus
  ou qu'une partie tourne. Le bouton « play » ouvre la confirmation d'arrêt au
  lieu de tuer le jeu, et la croix directionnelle répète après un appui tenu.
- **Sauvegardes automatiques.** Les instantanés Ludusavi avant lancement et
  après la session, ainsi que la synchronisation cloud à la sortie du jeu et
  après une installation, sont de nouveau branchés.
- **Bibliothèque illisible.** Un bandeau explique l'erreur, affiche le chemin
  de la configuration et empêche tout écrasement silencieux.
- **Scan de dossier.** Les jeux déjà présents sont signalés et décochés, le
  plafond de 50 résultats est annoncé, et l'ajout n'effectue plus un second
  scan qui pouvait décaler les index.
- **Ajout d'un jeu.** Quitter le champ Nom ne crée plus de jeu orphelin ; la
  recherche Steam part à la validation.
- **Erreurs réseau.** Un échec de médias, succès, actualités ou extras n'est
  plus mis en cache jusqu'au redémarrage ; changer une clé API ou un compte de
  boutique vide les caches.
- **Russe.** La racine du catalogue existe avant les compléments, ce qui
  restaure les clés `pv.*`, `web.*`, `scan.*` et le bandeau de bibliothèque.
- **Unités de taille.** Les sauvegardes utilisent o/Ko/Mo/Go en français et
  B/KB/MB/GB dans les autres langues.
- **Session de jeu.** Suivi du groupe de processus, `waitforexitandrun` pour
  Proton, point de contrôle par minute, `SIGPIPE` ignoré par le jeu et arrêt
  progressif avant `SIGKILL`.
- **Clavier.** `Ctrl+Q` quitte, `Ctrl+F` ouvre la recherche, et Entrée sur un
  bouton focalisé ne lance plus le jeu sélectionné.
- **Quitter.** Le menu Deck ferme réellement Quark, même avec la zone de
  notification active.

### Modifié

- La langue de l'interface suit la locale du bureau au premier lancement.
- Les clés API Steam et itch.io sont masquées dans les formulaires.
- Les dossiers de sauvegarde personnalisés sont listés et peuvent être retirés.

## [2.2.8] - 2026-11-29

### Ajouté

- À l'ajout d'un jeu, Quark cherche les fiches Steam du même nom ; la fiche
  choisie remplit l'AppID, les métadonnées et les illustrations manquantes.
- **Réglages du jeu → Données** propose la même recherche pour relier un jeu
  existant à sa fiche Steam.
- Une synchronisation Steam importe automatiquement les jeux repérés, avec une
  barre de progression, puis complète leurs métadonnées.
- Le retrait d'un jeu propose de supprimer aussi son dossier d'installation
  (décoché par défaut, refusé pour les dossiers système et les liens).
- Un jeu ajouté récupère automatiquement ses illustrations en arrière-plan.

### Corrigé

- **Choisir une image** est nettement plus rapide : sondes d'images en
  parallèle, délai de trois secondes, liste gardée cinq minutes.
- Une installation GOG dont un exécutable secondaire manque n'est plus perdue :
  le dossier est retrouvé par son manifeste, enregistré, et l'exécutable absent
  est signalé.
- **Désinstaller** retrouve le dossier par son manifeste et, s'il a déjà
  disparu, nettoie seulement l'enregistrement au lieu d'échouer.

### Modifié

- Les valeurs par défaut sont copiées à l'ajout : les modifier ne touche plus
  les jeux existants.
- Une installation de boutique absente du disque est marquée désinstallée au
  démarrage et après synchronisation.
- La liste des jeux n'affiche plus la pastille de statut ; le statut se change
  par le clic droit.
- La fiche d'un jeu perd le menu de statut et le bouton Sites.
- Les images proposées pour les illustrations sont filtrées sur celles que le
  serveur sert encore.

### Retiré

- La comparaison des succès entre boutiques et son bouton.

## [2.2.7] - 2026-11-28

### Corrigé

- La mise à jour automatique vérifie le binaire téléchargé avec `--version` au
  lieu de `--help`. Depuis 2.2.6, le contrôle lisait la ligne
  `Usage: quark [--demo | --demo-empty | --deck]` et refusait toutes les
  releases avec « la version du binaire ne correspond pas ».
- Le test du vérificateur distingue maintenant les deux arguments : la
  régression ne peut plus passer.
- Une installation 2.2.6 doit être remplacée une fois manuellement par 2.2.7 ;
  les mises à jour suivantes fonctionnent depuis l'application.

### Documentation

- README, wiki et site sont publiés sur `main` avec les captures et les textes
  de la 2.2.6.

## [2.2.6] - 2026-11-28

### Corrigé

- L'onglet **Boutiques & outils** s'ouvre de nouveau : les comptes et les outils
  sont rendus au lieu de laisser la page inchangée.
- **Mes jeux → Comptes** ouvre la page des comptes de boutiques au lieu
  d'échouer sur un rendu incomplet.
- La page des comptes propose les bonnes actions : identifiants Steam, clé
  itch.io, connexion Epic/GOG, déconnexion et installation des outils.
- Une réponse partielle de `providers_data` n'empêche plus l'onglet de
  s'afficher.
- Le libellé « Vérifier les mises à jour » du premier lancement est traduit dans
  les six langues de l'interface.

### Interface

- Retrait des pastilles « Hérité » dans les réglages d'un jeu. Le bouton
  **Défaut** reste disponible pour revenir aux valeurs globales.
- Interface 2.1.1 conservée : aucune maquette ni navigation modifiée.

### Documentation

- Captures du README, du wiki et du site régénérées avec les jaquettes et les
  bannières Steam réelles de chaque jeu.

## [2.2.5] - 2026-11-28

### Ajouté

- Héritage global → jeu pour les arguments, Proton, préfixe, anti-triche, umu,
  PROTON_LOG, options de lancement et variables d'environnement.
- Indicateur d'héritage, bouton « Défaut » et réinitialisation dans les réglages
  d'un jeu.
- Migration idempotente de `config.json`, avec sauvegarde avant réécriture.
- `quark --doctor` et scripts `tools/bump-version.sh`,
  `tools/check-version.sh`.

### Corrigé

- La connexion itch.io vérifie, enregistre et synchronise la clé en une action ;
  une réponse vide ne supprime plus le cache.
- La release exige un tag `v*` et un job de tests vert avant compilation.
- Les versions des trois manifestes sont alignées.

### Interface

- Interface 2.1.1 conservée : liste à gauche, fiche à droite. Seules les pages
  de réglages évoluent.

## [2.2.4] - 2026-11-28

### Corrigé

- Images de boutique, vignettes de médias et couvertures de recherche affichées
  de nouveau.
- CSP compatible avec les visuels distants.
- Recherche multi-sites stable quand un dialogue est fermé.

## [2.2.2] - 2026-11-28

### Modifié

- Retour définitif à l'interface 2.1.1.
- Recherche par extensions désactivée par défaut.

## [2.2.1] - 2026-11-27

### Ajouté

- Recherche par extensions configurable par manifeste HTTPS, sans exécution de
  code distant.

### Sécurité

- Hôtes validés et recherche désactivée tant qu'aucune source n'est configurée.

## [2.2.0] - 2026-11-27

### Ajouté

- Mises à jour signées, CSP stricte et permissions Tauri explicites.
- Bibliothèque modernisée, sans animation permanente.

### Sécurité

- Échappement HTML systématique des valeurs distantes.

## [2.1.1] - 2026-11-27

### Corrigé

- Recherche AnkerGames rétablie.
- Lecture des dimensions WebP sans décodage complet et décodage borné.

## [2.1.0] - 2026-11-26

### Ajouté

- Chargement progressif de « Mes jeux », filtres mémorisés et recherche
  multi-sites avec erreurs par source.

## [2.0.2] - 2026-11-26

### Corrigé

- Volume des bandes-annonces mémorisé et synchronisé avec les contrôles natifs.
- Icône de notification et instance unique fiabilisées.

## [2.0.1] - 2026-11-26

### Ajouté

- Interface affinée, personnalisation en deux onglets et traduction russe.

## [2.0.0] - 2026-11-26

### Modifié

- Portage complet de l'interface vers Tauri 2 et iced.

[2.2.5]: https://github.com/Matheotaku4/Quark/releases/tag/v2.2.5
[2.2.4]: https://github.com/Matheotaku4/Quark/releases/tag/v2.2.4
[2.2.2]: https://github.com/Matheotaku4/Quark/releases/tag/v2.2.2
[2.2.1]: https://github.com/Matheotaku4/Quark/releases/tag/v2.2.1
[2.2.0]: https://github.com/Matheotaku4/Quark/releases/tag/v2.2.0
[2.1.1]: https://github.com/Matheotaku4/Quark/releases/tag/v2.1.1
[2.1.0]: https://github.com/Matheotaku4/Quark/releases/tag/v2.1.0
[2.0.2]: https://github.com/Matheotaku4/Quark/releases/tag/v2.0.2
[2.0.1]: https://github.com/Matheotaku4/Quark/releases/tag/v2.0.1
[2.0.0]: https://github.com/Matheotaku4/Quark/releases/tag/v2.0.0
