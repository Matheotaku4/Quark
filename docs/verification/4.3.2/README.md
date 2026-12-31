# Vérification de Quark 4.3.2

Date : 2026-12-31. Périmètre : correction des 27 points du cahier des charges
4.3.2 (priorités 1 à 4 : sécurité du stockage et du Crash Doctor, boutiques,
entrées, thèmes, internationalisation, performances et distribution), puis
publication de la version 4.3.2.

Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0, VM
partagée à 4 cœurs. Ni `flatpak`, ni `desktop-file-validate`, ni
`appstreamcli`, ni `flatpak-builder-lint`, ni `makepkg`, ni serveur X ou
Wayland, ni `weston`, ni `xvfb`, ni `xdotool`.

Statut : cette version est **publiée** : le tag `v4.3.2` pointe sur `cc830ad`
(commit d'épinglage), le commit de contenu est `cc58adb` et la release GitHub
`v4.3.2` contient 12 fichiers (4 archives et 8 fichiers de somme/signature).
La recette Flatpak est épinglée sur `cc58adb` (commit de contenu, captures
référencées sur `e09b9c1`) ; les sommes AUR ont été mises à jour après la
publication. La fiche versionnée dans le tag décrit l'état avant la
publication ; la version à jour est celle de `main`.

## Changements couverts

### Priorité 1 — sécurité des données (stockage et Crash Doctor)

- **Jobs de fond sans écrasement** (`src/storage.rs`, `src/crash.rs`,
  `src/disk.rs`, `quark/src/extra_maintenance.rs`, `quark/src/app_tools.rs`) :
  un déplacement, une désinstallation, un archivage, une restauration ou un
  correctif ne renvoie plus la bibliothèque entière ; l'interface reporte sur
  la fiche courante les seuls chemins du jeu concerné, et pour Crash Doctor
  uniquement le champ réellement modifié. Un jeu occupé par une tâche de
  stockage ou Crash Doctor ne peut plus être lancé, les deux familles
  s'excluent sur un même jeu et `running` est revérifié à la confirmation.
  Tests : `une_modification_concurrente_survit_a_un_deplacement_en_arriere_plan`,
  `une_modification_concurrente_survit_a_un_correctif_en_arriere_plan`,
  `un_correctif_de_prefixe_ne_touche_pas_aux_champs_et_l_annulation_restaure_sa_seule_variable`.
- **Archivage, déplacement et index** : un échec de suppression de la source
  après copie vérifiée garde la copie indexée et nomme son chemin ; un échec
  d'écriture d'index après restauration garde l'archive, marque le jeu
  installé et se rattrape au nouvel essai ; un index corrompu n'est jamais
  écrasé. Tests :
  `un_echec_de_suppression_apres_archivage_garde_l_archive`,
  `un_echec_d_index_apres_restauration_garde_l_archive_et_est_rattrapable`,
  `un_index_d_archives_corrompu_n_est_jamais_ecrase`.
- **Garde-fous de dossier et d'archive** : refus des dossiers descendants des
  données Quark, d'un préfixe, de la racine des sauvegardes ou d'une
  bibliothèque Steam, des dossiers manifestement personnels, préfixe Wine ou
  bibliothèque Steam, et des archives hors périmètre ou trop grosses ;
  extraction bornée en fichiers et octets, liens et fichiers spéciaux refusés.
  Tests : `un_dossier_partage_ou_gere_par_quark_est_refuse`,
  `une_archive_hors_perimetre_ou_trop_grosse_est_refusee`.
- **Crash Doctor** : historique borné en taille, chemins d'annulation validés
  (préfixe exact du jeu, sauvegarde dans `prefix-backups`, liens symboliques
  non suivis), historique enregistré avant toute mutation, sauvegardes des
  correctifs tronqués supprimées, réparation de préfixe et Winetricks soumis
  aux mêmes garde-fous que la recréation. Tests :
  `l_historique_refuse_des_chemins_hors_perimetre_et_les_liens`,
  `un_historique_trop_gros_ou_lien_n_est_pas_charge`,
  `un_echec_d_historique_annule_le_correctif_avant_mutation`,
  `reparer_et_winetricks_refusent_liens_et_dossiers_non_prefixes`,
  `les_sauvegardes_des_correctifs_tronques_sont_supprimees`.
- **Recettes Crash Doctor** : les motifs « high » exigent un contexte
  d'erreur, la ligne retenue est la dernière occurrence, une sortie rapide
  propre ne solde plus les correctifs, seuls les correctifs appliqués avant la
  session sont marqués aidés ou non aidés, la lecture du journal est bornée en
  octets réels. Tests :
  `les_mentions_sans_contexte_d_erreur_ne_donnent_pas_de_diagnostic_high`,
  `le_match_retenu_est_la_derniere_occurrence`,
  `une_sortie_rapide_propre_ne_solde_pas_les_correctifs`,
  `seuls_les_correctifs_anterieurs_a_la_session_sont_soldes`,
  `le_journal_est_lu_en_entier_borne_meme_s_il_est_tres_gros`.

### Boutiques, entrées, thèmes et i18n

- **Anti-triche** (`src/proton.rs`) : priorité Steam, bibliothèques
  secondaires puis Heroic/Lutris indépendante du tri alphabétique, dossiers
  vides ou sans contenu reconnu ignorés, `XDG_*_HOME` relatifs ignorés,
  fichier `version` borné. Tests :
  `l_ordre_des_runtimes_anti_triche_suit_steam_puis_bibliotheques_puis_heroic_lutris`,
  `un_dossier_anti_triche_vide_ou_sans_contenu_reconnu_est_ignore`,
  `les_chemins_xdg_relatifs_sont_ignores`,
  `le_fichier_de_version_d_un_runtime_est_borne`.
- **Epic Games et désinstallation** (`src/providers/epic_bridge.rs`,
  `src/providers/operations.rs`, `src/profile.rs`) : une synchronisation
  partielle garde les fiches absentes, le filtre Unreal/Fab ne retire plus de
  vrais jeux, les désinstallations comparent les chemins canoniques avec
  développement de `~`, réparent un record déjà désinstallé et gardent une
  édition locale volontaire. Tests :
  `une_synchro_epic_partielle_garde_les_fiches_absentes`,
  `desinstaller_compare_les_chemins_canoniques_et_developpes`,
  `la_migration_repare_un_record_deja_desinstalle`,
  `la_migration_garde_une_edition_locale_volontaire`,
  `comparable_path_developpe_tilde_et_resout_les_liens`.
- **X11 INCR** (`quark/src/x11.rs`) : délai des deux côtés, pas de
  réentrance, morceaux de plus de 4 Mio, transferts sortants multiples sans
  troncature, masque `PROPERTY_CHANGE` retiré, troncature UTF-8 propre. Tests :
  `les_morceaux_incr_couvrent_une_grande_selection`,
  `la_lecture_incr_reste_sous_la_limite_x11`,
  `la_troncature_utf8_ne_coupe_pas_un_caractere`.
- **IME Wayland** (`quark/src/wayland.rs`) : `delete_surrounding_text`
  convertit les octets du protocole en caractères et applique les suppressions
  dans l'ordre après un `commit_string`. Tests :
  `la_suppression_surrounding_compte_des_caracteres_et_non_des_octets`,
  `les_suppressions_surrounding_suivent_le_commit_dans_l_ordre`.
- **Thèmes** (`src/config/theme.rs`, `src/profile.rs`,
  `quark/src/views/theme_editor.rs`, `quark/src/views/settings.rs`) :
  `custom_themes` dans le profil portable, import JSON par collage et export
  JSON/CSS dans la galerie, `author`/`license` éditables et affichés, l'éditeur
  ne fige plus les valeurs non modifiées, lecture bornée avant le plafond de
  64. Tests : `les_themes_personnalises_voyagent_dans_le_profil`,
  `l_import_json_charge_un_theme_sans_le_figer`,
  `l_editeur_ne_fige_pas_les_valeurs_non_modifiees_d_un_theme_personnalise`,
  `les_themes_personnalises_sont_plafonnes_pendant_la_lecture`.
- **i18n** (`quark/assets/locales/*.json`, `quark/src/i18n.rs`) : 365 clés
  mortes retirées, trois phrases de sauvegarde cloud traduites, six catalogues
  triés (1 420 clés identiques, non vides), test de parité et d'ordre de tri,
  test des clés littérales du code. Tests :
  `les_six_catalogues_ont_les_memes_cles_et_des_textes_non_vides`,
  `chaque_cle_litterale_du_code_existe_dans_les_six_catalogues`.
- **Autostart** (`quark/src/autostart.rs`, `quark/src/app.rs`,
  `quark/src/views/settings.rs`) : chemin `APPIMAGE` sous AppImage, activation
  refusée sous Flatpak avec message dédié et case inactive, réglage remis à
  faux au démarrage sous Flatpak, `Icon=quark` cohérent. Tests :
  `l_appimage_est_lancee_par_son_propre_chemin`,
  `le_flatpak_est_reconnu_et_explique_le_refus`.

### Performances

- **Vue stockage et scan** (`quark/src/views/storage.rs`, `src/storage.rs`) :
  lignes virtualisées, mise en page en cache par révision, plus de clone du
  rapport au dessin ni de `is_dir()` par jeu, tailles mémoïsées par dossier,
  instantané compact au lieu de la bibliothèque complète, rescans concurrents
  et rapports périmés écartés. Tests :
  `la_plage_visible_couvre_les_lignes_du_defilement`,
  `la_mise_en_page_est_en_cache_et_ne_se_reconstruit_qu_a_une_nouvelle_revision`,
  `le_scan_memoise_les_tailles_et_utilise_un_instantane_compact`,
  `un_rapport_de_stockage_perime_est_ignore_et_un_rescan_est_rejoue`.
- **Crash Doctor hors fil UI** (`quark/src/extra_maintenance.rs`,
  `quark/src/app_tools.rs`) : historiques et analyse de journal chargés en
  tâche de fond, générations périmées ignorées, modale ouverte par événement.
  Tests : `le_crash_doctor_applique_un_historique_charge_hors_fil_ui`,
  `les_generations_crash_ignorent_les_reponses_perimees`,
  `un_crash_de_fin_de_session_ouvre_la_modale_par_evenement`.
- **Images et allocations** (`quark/src/images.rs`, `quark/src/gfx.rs`,
  `quark/src/ui.rs`, `quark/src/app.rs`) : dimensions contrôlées avant
  décodage (24 Mpx, 8192 px), couches protégées bornées, thème actif en `Arc`,
  galerie de thèmes construite une fois par révision, `tr()` sans
  `Box::leak`, table de colonnes du scaling fractionnaire en cache. Tests :
  `les_images_trop_grandes_sont_refusees_avant_decodage`,
  `les_couches_protegees_sont_bornees`,
  `la_table_de_colonnes_est_cachee_par_taille_et_bornee`.
- **Scénarios `--bench`** (`quark/src/bench.rs`) : nouveaux scénarios
  `storage` (650 jeux), `scroll-storage`, `crash`, `scroll-crash`, `themes` ;
  le budget `tools/perf-budget.sh` contrôle dessin moyen, p95, conversion des
  pixels et pic RSS sur les 11 scénarios, avec le meilleur de trois essais.

### Distribution et documentation

- **AUR et contrôles** : `bump-version.sh` met à jour sommes et `.SRCINFO` (ou
  `SKIP` explicite avant publication), `check-version.sh` vérifie `source=` et
  la cohérence des sommes, `update-aur-checksums.sh` régénère les sommes,
  `check-flatpak.sh` compare une liste unique de fichiers épinglés et contrôle
  le tag ; le metainfo ajoute une entrée sans écraser l'historique.
- **Dépendances optionnelles** (`docs/optional-dependencies.md`) : liste
  unique alignée sur AUR (`libpulse`, `libxkbcommon`, `winetricks`,
  `btrfs-progs`…), `.deb` (`pulseaudio-utils` ajouté en `Recommends`) et
  `src/sysdeps.rs` (umu-launcher, wl-clipboard, xclip, kdialog/zenity,
  ludusavi en plus des entrées existantes, `gst-libav` et vraie sonde
  `dlopen`). Test : `chaque_piece_de_la_liste_optionnelle_est_detectee`,
  `les_bibliotheques_dlopen_et_gst_libav_sont_detectees`.
- **CI release** (`.github/workflows/release.yml`, `perf.yml`, `flatpak.yml`,
  `rust.yml`) : dispatch manuel seulement depuis `main`, contrôle tag ↔
  version Cargo avant publication, workflows fumée, perf et Flatpak relancés
  sur tag.
- **Test de fumée Wayland** (`tools/wayland-smoke.sh`) : sélection posée avant
  le lancement en plus du cas après fenêtre, marges de temps élargies.
- **Flatpak** : runtime GNOME 51 aligné, captures du magasin mises à jour,
  `flatpak/README.md` corrigé.
- **Documentation** : `CHANGELOG.md`, `docs/release-notes.md`, `README.md`,
  `quark/README.md`, `site/index.html`, `wiki/Home.md` et pages wiki,
  `packaging/aur/quark-bin/README.md`, compteurs de tests et mesures à jour.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark/Cargo.toml --check` | verts |
| `cargo clippy --all-targets --all-features --locked -- -D warnings` (cœur) | vert |
| `cargo clippy --manifest-path quark/Cargo.toml --all-targets --locked -- -D warnings` | vert |
| `cargo test --locked` (cœur) | 818 passés, 5 ignorés (823), plus 2 `critical_flows` et 6 `gog_cloud_e2e` |
| `cargo test --manifest-path quark/Cargo.toml --locked` (natif) | 273 passés, 1 ignoré (274 ; HLS réseau réel) |
| `./tools/check-version.sh` | `Version alignée : 4.3.2` (sommes AUR `SKIP` avant publication, puis sommes réelles après) |
| `./tools/check-flatpak.sh` | vert après épinglage sur `cc58adb` et avec le tag `v4.3.2` local : manifeste, sources Cargo, metainfo, desktop, icône et captures cohérents ; valideurs externes absents, signalés |
| `./tools/perf-budget.sh quark/target/release/quark` | 3 passages consécutifs verts (`Budget de performance respecté.`), binaire release reconstruit |
| `cargo build --release --locked --manifest-path quark/Cargo.toml` | terminé en 3 min 53 s ; binaire `quark/target/release/quark` de 25 218 440 octets |
| `./quark/target/release/quark --version` | `Quark 4.3.2` |
| Clés des six langues | 1 420 clés identiques, non vides, triées en ordre ASCII, JSON valide |
| Captures `assets/screenshots/en/` | 6 PNG anglais 1000×680 régénérés (`home`, `store`, `settings`, `settings-themes`, `settings-crash`, `bigpicture`) |

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté avant la
publication. Scores : SPEC 6/10, DESIGN 6/10, CORRECTNESS 5/10, QUALITY 6/10.
Points corrigés ensuite :

- **Épinglage Flatpak et tag** : le tag est posé sur un commit d'épinglage qui
  désigne le commit de contenu (`commit: <SHA du contenu>`), et non sur le
  commit de contenu lui-même ; `check-flatpak.sh` vérifie désormais une seule
  liste de fichiers épinglés et la cohérence avec le tag ; `docs/release-notes.md`
  ne parle plus d'un épinglage sur le commit du tag.
- **Budget de performance** : seuils recalibrés sur la variance réelle du VM
  partagé (marge de 1,3 à 1,8 fois les meilleurs passages), meilleur de trois
  essais, trois passages consécutifs verts ; chiffres des README alignés.
- **Dépendances optionnelles** : `libpulse` (AUR) et `pulseaudio-utils`
  (`.deb`) ajoutés pour `pactl` ; `src/sysdeps.rs` complété pour umu-launcher,
  wl-clipboard, xclip, kdialog/zenity et ludusavi ; test de couverture ajouté.
- **Crash Doctor** : la fusion sur la fiche courante ne recopie plus `env` et
  `proton` en bloc ; elle ne remplace que la variable ou le runtime modifié par
  le correctif, ne touche à aucun champ pour les correctifs de préfixe, et
  l'annulation ne restaure que la variable concernée. Test ajouté.
- **i18n** : les six catalogues sont triés à nouveau, le test vérifie l'ordre
  de tri, `whatsnew.body` annonce 4.3.2 et le libellé d'autostart mentionne
  Flatpak (nouvelle clé `settings.startLoginFlatpak`).
- **Autostart Flatpak** : la case reste inactive sous Flatpak avec un message
  d'explication, et le réglage est remis à faux au démarrage au lieu
  d'afficher une erreur à chaque lancement.
- **Documentation** : note de version corrigée sur les scénarios de bench
  (sans affichage) et sur l'autostart ; `check-flatpak.sh` simplifié.

Point non retenu : le double modèle `Game` / `ScanGame` de `src/storage.rs`
n'est pas refactoré dans cette version ; la projection compacte est couverte
par le test d'instantané compact.

## Mesures avant/après

Mesures `--bench` en mode release sur la même VM partagée (meilleur de trois
essais, trois passages consécutifs du budget verts) :

| Scénario | 4.3.1 (même VM) | 4.3.2 |
| --- | --- | --- |
| `realistic` | 3,8–4,3 ms | 2,8–3,0 ms (p95 2,9–3,9 ms), 55–60 Mo |
| `customize` | 6,5–9,2 ms | 6,4–8,5 ms |
| `mygames` | non mesuré alors | 2,3–2,9 ms |
| `home` | non mesuré alors (budget 4 ms) | 2,6–2,9 ms |
| `library` | non mesuré alors (budget 4 ms) | 2,7–3,0 ms |
| `detail` | non mesuré alors (budget 5 ms) | 3,0–3,4 ms |
| `storage` (650 jeux) | scénario absent | 1,9–2,2 ms, 26 Mo |
| `scroll-storage` | scénario absent | 2,4–2,7 ms, 26 Mo |
| `crash` | scénario absent | 1,9–2,3 ms, 35 Mo |
| `scroll-crash` | scénario absent | 1,9–2,2 ms, 34–35 Mo |
| `themes` | scénario absent | 3,0–3,2 ms, 35 Mo |

Budget (`tools/perf-budget.sh`) : avant 4.3.2, six scénarios, dessin moyen et
pic RSS seulement (`realistic` 6 ms / 120 Mo, `mygames` 5 ms / 80 Mo,
`home` 4 ms / 90 Mo, `library` 4 ms / 70 Mo, `detail` 5 ms / 90 Mo,
`customize` 12 ms / 100 Mo). En 4.3.2 : 11 scénarios, dessin moyen, p95,
conversion des pixels et pic RSS, meilleur de trois essais ; `realistic`
4,5 ms / 80 Mo, `mygames` 4 ms / 45 Mo, `home` 4 ms / 60 Mo, `library`
4 ms / 60 Mo, `detail` 4,5 ms / 58 Mo, `customize` 11 ms / 66 Mo, `storage`
4 ms / 32 Mo, `scroll-storage` 4,5 ms / 32 Mo, `crash` 3,8 ms / 40 Mo,
`scroll-crash` 3,8 ms / 40 Mo, `themes` 5,5 ms / 40 Mo. Mémoire idle
documentée : My games ~39 Mo, Library ~40 Mo, Home ~46 Mo.

## Publication

- CI `main` verte sur `cc830ad` : runs `52936258619` (Rust), `52936258418`
  (flatpak), `52936258404` (perf), `52936258377` (visual). Le premier envoi
  sur `4e27565` avait échoué au lint du metainfo Flatpak (`screenshot-image-not-found`
  sur `v4.3.2` absent) ; les captures référencent maintenant le commit de
  contenu `e09b9c1` et le lint passe sur `main` comme sur le tag.
- Tag `v4.3.2` créé sur `cc830ad` (`Épingle la recette Flatpak 4.3.2 sur le
  commit de contenu`) puis poussé (tag léger, non déplacé ensuite). Workflow
  `release` (run `52937588659`) vert : job `guard` de 09:13:13Z à 09:13:16Z,
  job `test` de 09:13:24Z à 09:19:22Z, job `build` de 09:19:30Z à 09:29:11Z.
  Release publiée le 2026-12-31T09:29:03Z :
  https://github.com/Matheotaku4/Quark/releases/tag/v4.3.2 (non brouillon,
  pas une pré-release, 12 assets, corps identique à `docs/release-notes.md` à
  un saut de ligne final près).
- Workflows relancés sur le tag, tous verts : Rust `52937588733`, perf
  `52937588720`, flatpak `52937588644`.
- `sha256sum -c` sur les fichiers téléchargés : 4/4 OK (archive, `.deb`,
  AppImage, Flatpak). Signatures minisign vérifiées avec `assets/minisign.pub`
  (minisign 0.12) : 4/4 valides, commentaires de confiance compris.
- `quark --version` : `Quark 4.3.2` pour l'archive extraite, le `.deb` extrait
  (`Package: quark`, `Version: 4.3.2`) et l'AppImage
  (`APPIMAGE_EXTRACT_AND_RUN=1`). Pour le Flatpak, l'étape `Flatpak` du
  workflow `release` a exécuté `flatpak run io.github.matheotaku4.quark
  --version` avec succès avant de signer et publier le bundle ; `flatpak` est
  absent de ce conteneur.
- Sommes AUR `quark-bin` mises à jour depuis les assets publiés : archive
  `3ce0704898c53dd8b4aada12824f50107ce94ca1e95d030bc9ff9671afc8ff28`,
  `LICENSE`
  `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b`
  (inchangée) ; `packaging/aur/quark-bin/README.md` déjà à jour pour
  4.3.2-1 ; `tools/check-version.sh` reste vert sans note `SKIP`.
- Recette Flatpak épinglée sur `cc58adb` dans le tag ; `tools/check-flatpak.sh`
  vert et workflow `flatpak` vert sur `cc830ad` (construction complète et
  lints Flathub, sur `main` et sur le tag).
- Les commits postérieurs au tag (sommes AUR, cette fiche) sont sur `main`
  uniquement : le tag `v4.3.2` n'a pas été déplacé ; les binaires publiés sont
  construits depuis le tag `cc830ad`, dont le contenu applicatif est celui de
  `cc58adb`. Le tag reste immuable.

## Limites et risques restants

- La pré-édition IME Wayland n'est toujours pas dessinée (texte validé et
  suppression seulement) ; la correction porte sur le comptage en caractères
  et l'ordre des suppressions.
- Aucun serveur graphique dans ce conteneur : le test de fumée Wayland
  (`weston` + `wl-clipboard`) n'a pas été exécuté localement, le chemin X11
  n'a pas été validé bout en bout, et l'app_id Wayland sous Flatpak n'a pas
  été vérifié en session réelle. Les tests unitaires et les workflows CI
  couvrent ces chemins.
- Le journal de fin de session du jeu et `detail.log` sont encore lus hors
  job dans certains chemins ; les historiques et l'analyse Crash Doctor, eux,
  sont chargés en tâche de fond.
- Les valideurs Flatpak externes (`desktop-file-validate`, `appstreamcli`,
  `flatpak-builder-lint`), `flatpak` et `makepkg` sont absents de ce
  conteneur ; le workflow CI `flatpak` et le workflow `release` couvrent ces
  contrôles.
- AUR et Flathub ne sont pas publiés par ce dépôt : paquet `quark-bin` préparé
  (sommes, `.SRCINFO`, README) et recette Flathub épinglée et vérifiée par
  `tools/check-flatpak.sh`, sans envoi amont.
- Les captures `assets/screenshots/en/` sont des rendus de démonstration
  (pastille « Demo mode ») ; elles montrent l'interface anglaise actuelle.
