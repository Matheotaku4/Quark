# Vérification de Quark 4.3.6

Date : 2026-12-31. Périmètre : corriger les constats de l'audit 4.3.5
(priorités 1 à 3 du prompt 4.3.6), puis publier la version 4.3.6. Aucune
nouvelle fonctionnalité de la feuille de route ; Flathub non soumis.

Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0, VM
partagée à 4 cœurs. Ni `flatpak`, ni `desktop-file-validate`, ni
`appstreamcli`, ni `flatpak-builder-lint`, ni `makepkg`, ni serveur X ou
Wayland dans le conteneur.

Statut : **publiée**. Release GitHub `v4.3.6` publiée le 2026-12-31 à
22:40:36 UTC (12 assets). Commits : contenu `d696efd`, épinglage Flatpak
`916bdfb`, correctif de workflow et commit tagué `v4.3.6` = `eea2f49`.

## État point par point (prompt 4.3.6)

| Point | État | Preuve / limite |
| --- | --- | --- |
| 1. Un numéro = un comportement | corrigé | Bump 4.3.6 au premier commit (`a262c88`) ; correctif post-tag 4.3.5 (itch.io, fuzz, docs) livré ici ; `release.yml` refuse en dispatch manuel un tag ou une release existante ; CHANGELOG 4.3.5 ne revendique plus le correctif post-tag ; notes et fiche 4.3.6 figées sur le tag. |
| 2. Timeouts de téléchargement | corrigé | `net::download_client` sans timeout total (connexion 15 s, inactivité 60 s, DNS public, redirections contrôlées) utilisé par mods, artworks, itch.io, outils gérés et updater. Tests : `un_transfert_lent_depasse_l_ancien_delai_et_aboutit`, `une_lecture_sans_activite_est_abandonnee`, `un_transfert_lent_depasse_l_ancien_delai_sans_echouer`. |
| 3. Verrou Crash Doctor par jeu | corrigé | Registre `prefix_jobs` par identifiant de jeu (jeton, nature, libellé), indépendant de l'affichage ; `CrashFixDone`/`CrashUndoDone`/`WinetricksRun` portent le jeton ; gardes lancer/archiver/déplacer/désinstaller/restaurer/Btrfs, fiche, groupes, fusion, cache, préfixe orphelin ; Winetricks manuel avec préfixe isolé, sans lien ni partage, sauvegarde des registres. Tests : `un_job_de_prefixe_bloque_les_actions_sur_le_meme_jeu_sans_dependre_de_la_selection`, `un_evenement_de_fin_perime_ne_libere_pas_le_verrou`, `winetricks_manuel_libere_son_jeton_et_remplit_la_modale`, `le_prefixe_winetricks_manuel_exige_un_dossier_isole_et_non_partage`, `un_lien_symbolique_dans_le_prefixe_refuse_le_winetricks_manuel`, `la_sauvegarde_du_registre_winetricks_est_restauree_apres_echec`. |
| 4. Restes perte de données | corrigé | Restauration qui met de côté un dossier partiel et reprend, extraction par dossier temporaire renommé, déplacement qui adopte la copie vérifiée (`storage.moveLeftover`) ; dossier générique partagé refusé avec contenu nommé ; trim après persistance et échec partiel annulable ; préfixe partagé/liens refusés avant mutation ; undo avec préfixe sûr, destination non symbolique et chemin affiché ; archives liées au nom du jeu, plafond 1 Tio + espace libre, empreinte SHA-256, ancêtres symboliques refusés ; `remplace-{fix_id}` nettoyé, historique corrompu protégé ; `safe_game_id` au chargement et canonicalisation ; modale Crash Doctor sur sortie anormale seulement. 15 tests ajoutés (voir `src/crash.rs`, `src/storage.rs`, `src/maintenance.rs`). |
| 5. Gel presse-papiers Wayland, OOM images | corrigé | Écriture Wayland dans un fil court dédié (4 écritures en attente max), sans bloquer le fil UI ; lectures locales/cache bornées (64/12 Mio), file 4+32, budget de décodage 10 Mio sur `main` (192 Mio en 4.3.6 ; abaissé pour qu'une bannière 1920×620 se décode seule et contenir le pic RSS de la fiche). Tests : `un_client_qui_ne_lit_pas_ne_bloque_pas_le_presse_papiers`, `les_ecritures_en_attente_sont_bornees_et_un_client_qui_ferme_libere_le_fil`, `une_jaquette_locale_de_plusieurs_gio_est_refusee_sans_lecture`, `le_budget_de_decodage_borne_les_decodages_simultanes`. |
| 6. Synchros GOG/itch conservatrices | corrigé | Complétude suivie (page vide, dernier lot, plafond) ; synchro tronquée = aucune suppression ; `merge_provider_sync` ne ressuscite plus les fiches supprimées ; secrets sous le même verrou, y compris `credentials::load` (migration Steam). Tests : `la_pagination_gog_distingue_une_lecture_complete_d_une_lecture_tronquee`, `la_pagination_itch_distingue_une_lecture_complete_d_une_lecture_tronquee`, `une_synchro_gog_tronquee_conserve_les_fiches_absentes`, `une_synchro_itch_incomplete_conserve_les_fiches_absentes`, `les_ecritures_de_secrets_ne_perdent_aucun_champ`. |
| 7. Sommes AUR réelles au tag | corrigé avec limite documentée | `bump-version.sh` écrit la somme réelle de `LICENSE` et met à jour `fuzz/Cargo.lock` ; `check-version.sh` vérifie `LICENSE` sur le fichier, refuse `SKIP` pour `LICENSE` et refuse `SKIP` pour l'archive sur `main` dès que le tag existe ; `release.yml` vérifie `LICENSE` et l'archive quand elle est renseignée (étape « Recette AUR vérifiée sur l'archive construite » passée sur le tag). Limite : la somme de l'archive n'existe qu'après construction ; le tag porte `SKIP` pour l'archive uniquement, puis `tools/update-aur-checksums.sh 4.3.6` a écrit sur `main` la somme réelle `dea1edfc…f39` et `LICENSE` `a6efc91b…88b` (procédure dans `packaging/aur/quark-bin/README.md` et `flatpak/README.md`). AUR non publié. |
| 8. Updater | corrigé | Sauvegarde conservée jusqu'au premier rendu réussi (`finish_startup` appelé dans `main.rs`), journal de remplacement avec restauration si coupure, signature minisign vérifiée en flux (64 Kio, plafond 512 Mio), redirections limitées aux hôtes GitHub. Tests : `la_mise_a_jour_3_7_4_vers_4_3_6_va_jusqu_au_demarrage_reussi`, `une_coupure_entre_les_renommages_restaure_l_ancien_binaire`, `une_coupure_apres_le_second_renommage_garde_la_sauvegarde`, `un_transfert_lent_depasse_l_ancien_delai_sans_echouer`. |
| 9. Runner fournisseurs | corrigé | Dépassement de 4 Mio tronqué et signalé, code de sortie conservé. Test `un_depassement_du_plafond_tronque_le_journal_sans_faire_echouer_la_commande`. |
| 10. Arrêt de session | corrigé | PID vérifié (`setsid`, heure de démarrage, identité SteamAppId/SteamGameId avant signal). Tests `un_pid_de_fichier_etranger_a_la_session_est_ignore`, `l_arret_steam_reverifie_l_identite_et_l_environnement_avant_le_signal`. |
| 11. VDF borné, fuzz élargi | corrigé | VDF : 8 Mio, profondeur 64, 262 144 jetons (tests `un_vdf_trop_profond_est_borne_sans_debordement_de_pile`, `un_vdf_trop_gros_ou_trop_bavard_est_refuse`) ; 8 cibles de fuzz, corpus versionné, artefacts téléversés, déclenchement sur les tags ; `cargo check --manifest-path fuzz/Cargo.toml --bins` vert. |
| 12. CI/packaging | corrigé | Flatpak : build du code courant sur branches (`ci-current.yml`), équivalence complète de l'arbre épinglé ; lockfiles documentés ; dependabot (`/`, `quark/`, `fuzz/`, actions) ; MSRV de l'app native vérifiée (1.89.0 compile) ; budget perf juge chaque essai ; `check-version.sh` couvre site, wiki, `whatsnew.body`, `fuzz/Cargo.lock` ; app-id Wayland = `FLATPAK_ID` sous Flatpak (contrôlé) ; limites Flatpak dans le metainfo et le wiki. |
| 13. Perf par image | corrigé | Signatures et `library_entries()` en O(1) par révision, rails d'accueil mémoïsés, culling réglages/thèmes/succès/mods/téléchargements/stockage, filtre mods mémoïsé, recherche normalisée une fois, aperçus de thèmes en cache. Tests : `les_caches_de_rendu_suivent_la_revision_de_la_bibliotheque`, `la_cle_de_recherche_est_normalisee_une_fois_et_stable`, `la_bande_visible_ecarte_les_cartes_hors_ecran`, `le_filtre_des_mods_garde_l_ordre_et_ne_melange_pas_les_recherches`, `l_apercu_en_cache_depend_du_contenu_et_de_la_taille`. Après les correctifs sur `main` (images hors clip ignorées, repli non mis en cache, budget de décodage 10 Mio), `themes` mesure 1,4–3,1 ms et `realistic` 1,4–2,2 ms de dessin moyen ; les seuils de `tools/perf-budget.sh` ont été resserrés (marges d'environ 1,04–1,2× sur les pics RSS et la conversion, 1,5–3,3× sur le dessin, au lieu de ×1,4–1,6). Mesures ci-dessous. |
| 14. Cache d'images disque borné | corrigé (rafraîchissement câblé après l'audit) | 512 Mio, TTL 30 jours, éviction LRU, écriture atomique, échecs non mis en cache, entrées corrompues remplacées, file de décodage 4+32. Rafraîchissement manuel : bouton « Vider le cache » dans Réglages → Illustrations (`ArtworkCache::refresh_all`, `clear_remote_cache`) qui vide cache disque et mémoire et oublie les échecs mémorisés ; le prochain affichage retélécharge. 6 tests ajoutés (`le_cache_disque_evince_les_entrees_les_plus_anciennes`, `le_cache_disque_expulse_les_entrees_expirees_apres_le_ttl`, `le_cache_disque_ecrit_de_facon_atomique`, `un_echec_de_telechargement_n_est_pas_mis_en_cache_et_une_entree_corrompue_est_remplacee`, `la_file_de_decodage_globale_est_bornee`, `le_compteur_du_cache_disque_ne_compte_pas_deux_fois_une_entree_remplacee`). |
| 15. Vidéo/Wayland/IME | corrigé, replis documentés | Stride paddé, buffering/gel, cadence du flux, HLS sur largeur physique (`set_scale` câblé), IME atomique au `Done` avec surrounding text borné, MIME bornés, timeouts collage/dépôt, multi-output, capture globale Wayland désactivée avec message compositeur. Tests : `le_stride_padde_est_gere_ou_refuse`, `la_cadence_du_flux_borne_les_echeances`, `la_qualite_hls_suit_la_largeur_physique`, `l_ime_applique_la_transaction_au_done`, `le_texte_environnant_de_l_ime_est_borne_et_place_en_fin`, `les_listes_de_types_mime_sont_bornees`, `un_transfert_sans_activite_expire`, `l_ecran_actif_donne_l_echelle_et_la_taille`. |
| 16. Fractional scaling | repli documenté | HLS sur largeur physique (fait) ; damage X11 limité au sous-rectangle modifié (`la_zone_abimee_x11_englobe_les_pixels_modifies`) ; Wayland : damage basé sur le diff de tampons, découpé en tuiles 64 px fusionnées en rectangles disjoints (`dirty_rects`, 16 rectangles max, sinon repli plein écran ; test `le_damage_wayland_est_decoupe_en_plusieurs_regions`) ; le canvas reste logique puis agrandi (flou possible à 1,25×/1,5×), documenté dans `main.rs` et les notes de version. |
| 17. i18n en CI | corrigé | Tests `les_placeholders_sont_identiques_dans_les_six_catalogues` et `les_cles_dynamiques_du_code_existent_dans_les_six_catalogues`, exécutés par `cargo test` en CI. |
| 18. Docs et mineurs | corrigé | Mesures README datées et étiquetées 4.3.6 ; `docs/unsafe-audit.md` rafraîchi ; wiki Flatpak et limites ; `.desktop` harmonisés ; `notify-send` documenté et ajouté (PKGBUILD, `.deb`, docs) ; autostart marqué `X-Quark-Managed=true` (2 tests) ; CI visuelle avec assertions ; import/export de thèmes par fichier ajoutés sur `main` (voir correctifs après audit). |
| 19. Cœur | corrigé | Extraction itch en flux bornée ; `safe_folder` 80 octets ; temporaire d'unpack xz unique ; jeton HMAC par jeu et horodatage borné ; file de téléchargements atomique et pause respectée ; garde de downgrade `schema_version` ; fusions `HashMap` ; clients HTTP partagés (`net::download_client_with`, utilisé aussi par l'updater). 12 tests ajoutés. |
| 20. Natif | corrigé, une limite restante | Presse-papiers plafonné à 4 Mio, troncature UTF-8 signalée (`toast.clipboardTruncated`) ; caches texte bornés en octets (`les_caches_de_texte_sont_bornes_en_octets`) ; verrous empoisonnés récupérés dans `backend.rs` ; Tab amène l'élément focalisé à l'écran (zone défilante), réglage « Réduire les animations » (défilements sans animation), import/export de thèmes par fichier (voir correctifs après audit). Limite : X11 vsync/Present absent (damage X11 réduit au sous-rectangle). |

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark/Cargo.toml --check` | verts |
| `cargo clippy --locked --all-targets -- -D warnings` (cœur) | vert |
| `cargo clippy --manifest-path quark/Cargo.toml --locked --all-targets -- -D warnings` | vert |
| `cargo test --locked` (cœur) | 861 passés, 0 échec, 5 ignorés ; plus 2 `critical_flows` et 6 `gog_cloud_e2e` (860 au tag, 861 sur `main` après l'audit) |
| `cargo test --manifest-path quark/Cargo.toml --locked` (natif) | 320 passés, 0 échec, 1 ignoré (HLS réseau réel) (313 au tag, 314 après l'audit, 319 après les correctifs, 320 après l'audit unique) |
| `cargo check --manifest-path fuzz/Cargo.toml --bins` | vert (8 cibles) |
| `./tools/check-version.sh` | `Version alignée : 4.3.6` (somme `LICENSE` réelle, archive `SKIP` avant tag) |
| `./tools/check-flatpak.sh` | vert (note d'épinglage avant réépinglage) |
| Workflows YAML | `yaml.safe_load` vert sur les 7 fichiers |
| `./tools/perf-budget.sh quark/target/release/quark` | vert, 11 scénarios, chaque essai jugé |
| Clés des six langues | 1 437 clés identiques, non vides, triées, JSON valide ; placeholders et clés dynamiques vérifiés (1 426 au tag, +2 clés du bouton de cache, +9 clés thèmes/réduction des animations sur `main`) |

## Mesures avant/après (garde-fous)

- **Binaire release** : `quark/target/release/quark` 25 388 936 octets (25,4 Mo)
  contre 25,2 Mo pour la 4.3.5 publiée ; `--version` = `Quark 4.3.6`.
- **Tests** : cœur 824 → 861 passés (5 ignorés), plus 2 + 6 comme avant ; natif
  277 → 320 passés (1 ignoré). 72 tests ajoutés pour la 4.3.6 (860 / 313 au
  tag), 2 après l'audit, 5 après les correctifs sur `main` et 1 après l'audit
  unique, nommés dans le tableau et les sections ci-dessous.
- **Clippy/fmt** : verts des deux côtés avant et après.
- **Bench `themes`** : mesure A/B isolée de l'optimisation 4.3.6 3,00 →
  1,91 ms de dessin moyen (p95 5,11 → 2,20 ms). Après les correctifs sur
  `main` : 1,35–1,43 ms de moyenne au calme (p95 1,43–1,60 ms) ; pire essai
  du budget sur la VM partagée 1,77–3,13 ms (p95 2,13–5,38 ms), pic RSS
  30,5–30,6 Mo (seuils resserrés 5,5 / 9,5 / 5,0 / 36) — objectif « nettement
  sous 5,2–8,0 ms » atteint.
- **Bench `realistic`** : avant correctifs 70,5 Mo de pic RSS au calme (81,4
  Mo sous charge, seuil 80 Mo) ; après correctifs 53,7–54,6 Mo sur 12 essais
  avec visuels de démo (48,9–56,7 Mo sans), pic 59,9 Mo pour le pire essai
  du budget sous charge, sous le garde-fou 61 Mo (seuil resserré 62). Dessin
  moyen 1,35–2,19 ms au calme (p95 1,48–1,68 ms), pire essai du budget 1,55
  ms / p95 1,71 ms / conversion 1,45 ms. A/B isolé 4.3.6 : 3,26 → 2,02 ms.
- **Budget complet** (`artifacts/perf-437-final.log`, seuils resserrés) : les
  11 scénarios passent, pire essai : `realistic` 1,55 ms / 59,9 Mo ; `mygames`
  1,42 ms / 33,5 Mo ; `home` 1,74 ms / 39,9 Mo ; `library` 2,48 ms / 45,8 Mo ;
  `detail` 2,82 ms / 43,4 Mo ; `customize` 6,37 ms / 39,6 Mo ; `storage` 1,63
  ms / 30,6 Mo ; `scroll-storage` 2,77 ms / 30,6 Mo ; `crash` 2,50 ms / 39,1
  Mo ; `scroll-crash` 2,47 ms / 39,0 Mo ; `themes` 1,77 ms / 30,5 Mo.
- **RSS cage 1280×720 (650 My games + 10 jeux)** : non remesuré ici (pas de
  serveur graphique dans le conteneur) ; les valeurs 4.3.5 restent la
  référence (My Games ~41 Mo, Library ~39 Mo, accueil ~45 Mo, CPU ~0 % au
  repos) et les pics `--bench` restent sous les budgets.
- **Fumée Wayland avec sélection posée avant démarrage** : non exécutable
  dans le conteneur ; couverte par le job `wayland` de `rust.yml` (Weston +
  `wl-clipboard` + `tools/wayland-smoke.sh`) sur le commit tagué.

## Limites et risques restants

- La somme SHA-256 de l'archive AUR n'existe pas avant la construction de la
  release : le tag porte la somme `LICENSE` réelle et `SKIP` pour l'archive ;
  la procédure post-publication depuis `main` est documentée et
  `check-version.sh` refuse `SKIP` dès que `main` avance après le tag.
- Scaling fractionnaire : canvas logique agrandi (flou possible), damage
  Wayland par tuiles issues du diff de tampons (16 rectangles max), damage
  X11 par sous-rectangle.
- Capture globale Wayland : désactivée dans les réglages, à configurer dans
  le compositeur.
- X11 vsync/Present non ajouté (pas de serveur X avec Present dans le
  conteneur pour le vérifier).
- Aucun serveur graphique ni outil Flatpak/AUR dans le conteneur ; les
  workflows CI `rust`, `flatpak`, `perf`, `visual` et `release` couvrent ces
  contrôles.
- AUR et Flathub ne sont pas publiés par ce dépôt ; rien n'est soumis.

## Publication

- **Tag `v4.3.6`** : créé sur `916bdfb` puis recréé sur `eea2f49` avant toute
  publication, le premier déclenchement ayant échoué à l'analyse de
  `release.yml` (expression Actions `${{sums[0]}}` remplacée par une variable
  shell). Aucune release n'existait encore. `v4.3.5` n'a pas bougé.
- **Release GitHub** : `v4.3.6`, non brouillon, non préversion, publiée le
  2026-12-31 à 22:40:36 UTC ; corps identique à `docs/release-notes.md`.
- **Workflow `release` (run 53048042982)** : `guard` vert (22:24:46–22:24:56),
  `test` vert (22:30:00–22:33:45, `check-version.sh` et `check-flatpak.sh`
  compris), `build` vert (22:33:50–22:40:41), étapes « Recette AUR vérifiée »
  et « Signature minisign » vertes.
- **Workflows sur le commit tagué `eea2f49`** : Rust 53048042940 vert,
  flatpak 53048043010 vert, perf 53048042986 vert, Fuzz 53048043046 vert,
  visual 53048035804 vert ; runs du push `main` 53048035728 (Rust),
  53048035784 (flatpak), 53048035761 (perf) verts.
- **Assets (12)** téléchargés et contrôlés : `sha256sum -c` OK pour les 4
  archives ; signatures minisign 0.12 vérifiées avec `assets/minisign.pub`
  pour les 4 (`Signature and comment signature verified`).

| Archive | Taille (octets) | SHA-256 |
| --- | ---: | --- |
| `quark-4.3.6-linux-x86_64.tar.gz` | 11 103 241 | `dea1edfc8be36b3b621d27ff875f0e671555f945ad79f1d5ab5e34b231429f39` |
| `quark-4.3.6-linux-x86_64.deb` | 8 309 106 | `4e3fa7f1c446b2a5ab26e4cb7051a48fbcc71067afa60cdac47cd147c1622cb8` |
| `quark-4.3.6-linux-x86_64.AppImage` | 11 061 752 | `72cfd6251e2fe1d9f6ddad87c42d0c5b9379975c5bf20eceb81b722f26c63398` |
| `quark-4.3.6-linux-x86_64.flatpak` | 7 609 064 | `2fd80c995718fd1a44c0ad1af214ded40d0fe6528f8a6dda2e63e333430013df` |

- **Version contrôlée** : `Quark 4.3.6` pour l'archive extraite, le binaire du
  `.deb` et l'AppImage ; `dpkg-deb` : `Package: quark`, `Version: 4.3.6`,
  `Architecture: amd64`, `Installed-Size: 24832` Kio.
- **Sommes AUR** : `packaging/aur/quark-bin/PKGBUILD` et `.SRCINFO` portent
  archive `dea1edfc8be36b3b621d27ff875f0e671555f945ad79f1d5ab5e34b231429f39`
  et `LICENSE` `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b` ;
  `./tools/check-version.sh` est vert sans note `SKIP`. AUR non publié.
- **Commit post-publication** : sommes AUR et cette fiche, poussés sur `main`
  après la release (commit `132547e`, workflows verts) ; CI `main` vérifiée
  après les correctifs d'audit.

## Correctifs après l'audit de fin de travail (sur `main`, hors tag)

L'audit unique demandé après la publication a relevé deux points utiles et
plusieurs points secondaires, corrigés sur `main` sans déplacer le tag
`v4.3.6` :

- **Perte de sauvegarde dans le trim manuel du Crash Doctor** :
  `analyze_last_log_in` appelait `trim_history` (qui supprime les sauvegardes)
  avant `save_history_in`. Nouvel helper `trim_and_save_history` qui tronque
  une copie, enregistre, puis supprime les sauvegardes seulement après
  succès. Test : `une_analyse_manuelle_ne_supprime_aucune_sauvegarde_si_l_ecriture_echoue`
  (écriture simulée en échec, sauvegardes intactes, puis troncature réussie).
- **Rafraîchissement des jaquettes** : `ArtworkCache::refresh` et
  `invalidate_remote` étaient du code mort. Remplacés par `refresh_all` /
  `clear_remote_cache`, câblés au bouton « Vider le cache » (Réglages →
  Illustrations, 2 clés i18n dans les 6 langues) ; le compteur d'octets du
  cache disque soustrait désormais l'entrée remplacée. Test :
  `le_compteur_du_cache_disque_ne_compte_pas_deux_fois_une_entree_remplacee`.
- **Mineurs** : commentaire de `main.rs` corrigé (damage Wayland = rectangle
  englobant, X11 = sous-rectangle) ; `#[allow(dead_code)]` obsolètes retirés
  de `media.rs` (`set_scale`) et `window.rs` (`supports_global_shortcut`).
- **Contrôles après correctifs** : fmt et clippy `-D warnings` verts des deux
  côtés ; cœur 861 passés / 5 ignorés (+ 2 + 6), natif 314 passés / 1 ignoré ;
  `check-version.sh` et `check-flatpak.sh` verts.
- **Non corrigé lors de l'audit (traité dans la suite ci-dessous pour le
  client HTTP et les seuils perf)** : duplication du client HTTP entre
  `net.rs` et `update.rs`, seuils perf relevés (voir point 13) ; reste la
  taille de `app.rs` / `settings.rs` / `wayland.rs`.

### Suite sur `main` (points restants du prompt)

- **Réduire les animations** : champ `reduce_motion` dans les réglages
  (défaut faux, ancienne config conservée par `serde(default)`), bascule
  « Réduire les animations » dans Réglages → Interface ; le défilement animé
  saute directement à la cible quand il est actif. Test
  `le_defilement_reduit_saute_directement_a_la_cible`.
- **Tab scroll-into-view** : quand Tab déplace le focus vers un élément hors
  de la zone visible d'un `ScrollFrame`, la vue défile pour l'amener à
  l'écran (sans animation si reduced-motion). Test
  `tab_amene_a_l_ecran_un_element_hors_de_la_zone_visible`.
- **Import/export de thèmes par fichier** : import d'un fichier
  `.json`/`.quarktheme` (16 Kio max) par sélecteur de fichier ou en collant
  le texte ; export par dossier + nom via une modale, écriture atomique
  (fichier temporaire puis renommage), 8 clés i18n dans les six langues.
  Tests `l_import_par_fichier_charge_le_theme_et_refuse_un_fichier_trop_gros`
  et `l_export_de_theme_ecrit_un_fichier_atomique_et_un_nom_sur`.
- **Damage Wayland** : `dirty_rects` compare les tampons par tuiles de
  64 px, fusionne les tuiles modifiées en rectangles disjoints (16 max) et
  envoie un `damage_buffer` par rectangle ; au-delà, repli plein écran.
  Test `le_damage_wayland_est_decoupe_en_plusieurs_regions`.
- **Images et pic RSS `realistic`** : une illustration hors du clip courant
  n'est ni demandée, ni décodée, ni protégée en cache (rangées de marge du
  culling) ; pendant l'attente d'une source, le repli procédural est dessiné
  sans être mis en cache en couche ; budget mémoire de décodage global
  abaissé de 192 Mio à 10 Mio (`DECODE_BUDGET_BYTES`), pour qu'une bannière
  1920×620 (~9,1 Mio estimés) se décode seule au lieu de s'allouer en même
  temps que les autres images de la fiche. Pic RSS `realistic` ramené de
  70,5 Mo (81,4 Mo sous charge, pic transitoire de la fiche à 69–74 Mo) à
  53,7–54,6 Mo sur 12 essais avec visuels de démo (48,9–56,7 Mo sans ; pire
  essai du budget 59,9 Mo sous charge), sous le garde-fou 61 Mo. Tests
  `une_illustration_hors_ecran_n_est_ni_demandee_ni_mise_en_cache` et
  `une_couche_demandee_reste_protegee_en_attendant_son_decodage`.
- **Seuils du budget de performance** : `tools/perf-budget.sh` resserré
  (realistic 7,0/12,0/5,5/62 ; mygames 5,5/9,5/5,0/40 ; home
  7,5/12,0/5,5/52 ; library 6,0/10,0/5,0/54 ; detail 6,5/11,0/5,0/52 ;
  customize 15,0/32,0/5,5/58 ; storage 4,5/8,0/5,0/34 ; scroll-storage
  5,5/9,5/5,0/34 ; crash et scroll-crash 4,5/8,0/5,0/42 ; themes
  5,5/9,5/5,0/36).
- **Correctifs après l'audit unique de ces correctifs** :
  - Manette : `Focusable::is_visible()` filtre les éléments hors de la zone
    visible dans `deck_scope` (la manette ne peut plus viser un contrôle
    invisible ; au bord, la zone défile comme avant). Test
    `la_manette_ignore_les_elements_hors_de_la_zone_visible`.
  - Export de thème : temporaire créé en exclusivité (`create_new`, jamais
    de lien symbolique suivi), `sync_all`, suffixe réessayé si le nom est
    pris ; test du lien symbolique planté ajouté à
    `l_export_de_theme_ecrit_un_fichier_atomique_et_un_nom_sur`.
  - Import de thème : le message « fichier trop volumineux » passe par la clé
    i18n `theme.importTooLarge` (six langues, 1 437 clés au total) ; le titre
    de modale n'est plus utilisé comme message d'erreur dans `app.rs`.
  - Budget de performance : seuil de pic RSS `realistic` ramené de 70 à
    62 Mo ; commentaire de marges corrigé (1,04–1,2× sur les pics RSS et la
    conversion, 1,5–3,3× sur le dessin).
  - Contrôles : fmt et clippy `-D warnings` verts des deux côtés ; natif
    320 passés / 1 ignoré ; cœur 861 inchangé ; budget vert sur 11 scénarios
    (`artifacts/perf-437-final.log`).
- **Client HTTP de l'updater** : `net::download_client_with` met en cache un
  client par politique de redirections ; `update.rs` réutilise le client
  `github` au lieu de dupliquer constantes et redirections.
- **Contrôles après ces correctifs** : fmt et clippy `-D warnings` verts des
  deux côtés ; cœur 861 passés / 5 ignorés (+ 2 + 6) ; natif 320 passés /
  1 ignoré ; `check-version.sh` et `check-flatpak.sh` verts ; clés 1 437
  identiques ; budget de performance vert sur 11 scénarios, chaque essai jugé
  (`artifacts/perf-437-final.log`).
