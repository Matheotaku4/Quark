# Vérification de Quark 4.3.7

Date : 2027-01-01. Périmètre : traiter les points restants du prompt 4.3.6
(accessibilité clavier et manette, thèmes par fichier, damage Wayland, images
et mémoire, client HTTP, budget de performance), corriger les alertes de
sécurité des dépendances apparues sur `main`, puis publier la version 4.3.7.
Aucune nouvelle fonctionnalité de la feuille de route ; Flathub non soumis.

Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust 1.101.0, VM
partagée à 4 cœurs. Ni `flatpak`, ni `desktop-file-validate`, ni
`appstreamcli`, ni `flatpak-builder-lint`, ni `makepkg`, ni `minisign`, ni
serveur X ou Wayland dans le conteneur.

Statut : **en préparation**.

## Contenu et preuves

| Sujet | État | Preuve / limite |
| --- | --- | --- |
| Accessibilité : réduction des animations | corrigé | Champ `settings.reduce_motion` (défaut faux, ancienne config conservée), bascule « Réduire les animations » dans Réglages → Interface ; le défilement animé saute à la cible quand il est actif. Test natif `le_defilement_reduit_saute_directement_a_la_cible`. |
| Accessibilité : Tab amène le focus à l'écran | corrigé | Si Tab déplace le focus hors de la zone visible d'un `ScrollFrame`, la vue défile pour l'amener à l'écran (sans animation si reduced-motion). Test `tab_amene_a_l_ecran_un_element_hors_de_la_zone_visible`. |
| Manette Deck | corrigé | `Focusable::is_visible()` filtre les éléments hors de la zone visible dans `deck_scope` ; au bord, la zone défile comme avant. Test `la_manette_ignore_les_elements_hors_de_la_zone_visible`. |
| Thèmes par fichier | corrigé | Import `.json`/`.quarktheme` (16 Kio max) par sélecteur ou texte collé, message traduit `theme.importTooLarge` ; export par dossier + nom via une modale, écriture atomique et exclusive (`create_new`, `sync_all`, suffixe réessayé, lien symbolique non suivi). Tests `l_import_par_fichier_charge_le_theme_et_refuse_un_fichier_trop_gros` et `l_export_de_theme_ecrit_un_fichier_atomique_et_un_nom_sur`. 7 clés de thème ajoutées ; 1 437 clés au total dans les six langues. |
| Damage Wayland | corrigé | `dirty_rects` compare les tampons par tuiles de 64 px, fusionne les tuiles modifiées en rectangles disjoints (16 max) et envoie un `damage_buffer` par rectangle ; repli plein écran au-delà. Test `le_damage_wayland_est_decoupe_en_plusieurs_regions`. Limite : damage issu du diff de tampons, pas par vue. |
| Images et mémoire | corrigé | Une illustration hors du clip courant n'est ni demandée, ni décodée, ni protégée en cache ; le repli d'attente n'est pas mis en couche ; budget global de décodage abaissé de 192 Mio à 10 Mio (`DECODE_BUDGET_BYTES`). Tests `une_illustration_hors_ecran_n_est_ni_demandee_ni_mise_en_cache` et `une_couche_demandee_reste_protegee_en_attendant_son_decodage`. Pic RSS `realistic` mesuré sous le garde-fou 61 Mo (voir Mesures). |
| Réseau | corrigé | Client HTTP de téléchargement partagé par politique (`net::download_client_with`), réutilisé par l'updater (`update.rs`) pour les redirections GitHub. |
| Crash Doctor | corrigé | L'analyse manuelle du journal tronque l'historique et supprime les sauvegardes des anciens correctifs seulement après une écriture réussie (`trim_and_save_history`). Test `une_analyse_manuelle_ne_supprime_aucune_sauvegarde_si_l_ecriture_echoue`. |
| Cache des jaquettes | corrigé | Bouton « Vider le cache » dans Réglages → Illustrations (`ArtworkCache::refresh_all`, `clear_remote_cache`) : vide les caches disque et mémoire, oublie les échecs, abandonne les décodages différés, ignore les résultats déjà en vol et supprime les fichiers temporaires du cache disque ; le compteur d'octets ne compte plus deux fois une entrée remplacée et ne garde que les octets réellement restants si une suppression échoue. Tests `le_compteur_du_cache_disque_ne_compte_pas_deux_fois_une_entree_remplacee` et `le_vidage_du_cache_memoire_ignore_les_resultats_en_attente`. |
| Sécurité des dépendances | corrigé | `ammonia` 4.2.7 → 4.2.9 (RUSTSEC-2026-0756 / CVE-2026-163707, panique sur des blocs CSS très imbriqués dans `style` si `filter_style_properties` est activé ; le `Builder::default()` de Quark ne l'active pas) et `zbus`/`zbus_macros` 5.19.2 → 5.19.3 (RUSTSEC-2026-0752, interblocage d'un service D-Bus ; `ksni` 0.3.9 utilise zbus 5). Lockfiles cœur/natif, `flatpak/cargo-sources.json` et recette Flatpak alignés ; `cargo deny check` vert pour le cœur et l'app native. |
| Budget de performance | resserré, vert | Seuils de `tools/perf-budget.sh` abaissés (dessin, conversion, pics RSS ; `realistic` 62 Mo au lieu de 80 ; `themes` 5,5 / 9,5 ms / 36 Mo) ; chaque essai des trois est jugé. Les 11 scénarios passent sur le binaire release 4.3.7 (journal `artifacts/perf-437-final.log`). |
| Version et distribution | prêt | Version 4.3.7 : manifestes, lockfiles, README, site, métadonnées Flatpak (entrée datée), AUR `quark-bin` (somme `LICENSE` réelle, archive `SKIP` avant publication), `whatsnew.body` dans les six langues, notes `docs/release-notes.md`, wiki et cette fiche. Recette Flatpak épinglée sur le commit de contenu. `check-version.sh` et `check-flatpak.sh` verts. |

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark/Cargo.toml --check` | verts |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` (cœur) | vert |
| `cargo clippy --manifest-path quark/Cargo.toml --locked --all-targets -- -D warnings` | vert |
| `cargo test --locked` (cœur) | 861 passés, 0 échec, 5 ignorés ; plus 2 `critical_flows` et 6 `gog_cloud_e2e` |
| `cargo test --manifest-path quark/Cargo.toml --locked` (natif) | 321 passés, 0 échec, 1 ignoré (HLS réseau réel) |
| `cargo deny check` (cœur) | vert : advisories, bans, licenses et sources ok |
| `cd quark && cargo deny --config ../deny.toml check` | vert : advisories, bans, licenses et sources ok |
| `cargo check --manifest-path fuzz/Cargo.toml --bins` | vert (8 cibles) |
| `./tools/check-version.sh` | `Version alignée : 4.3.7` (somme `LICENSE` réelle, archive `SKIP` avant tag) |
| `./tools/check-flatpak.sh` | vert (manifeste, sources Cargo, metainfo, desktop et icône cohérents) |
| Workflows YAML | `yaml.safe_load` vert sur les 8 fichiers |
| `./tools/perf-budget.sh quark/target/release/quark` | vert, 11 scénarios, chaque essai jugé |
| Clés des six langues | 1 437 clés identiques, non vides, triées, JSON valide ; placeholders vérifiés (1 426 au tag 4.3.6, +11 depuis) |
| `git diff --check` | propre |

## Mesures

- **Binaire release** : `quark/target/release/quark` 25 477 128 octets
  (25,5 Mo, contre 25,4 Mo pour la 4.3.6 publiée) ; `--version` =
  `Quark 4.3.7`.
- **Tests** : cœur 861 passés (5 ignorés), plus 2 `critical_flows` et 6
  `gog_cloud_e2e` ; natif 321 passés (1 ignoré). Au tag 4.3.6 : 860 / 313.
  Depuis le tag : +8 tests natifs et +1 test cœur.
- **Clés i18n** : 1 437 clés par langue (1 426 au tag 4.3.6) ; +2 clés du
  cache, +2 clés de réduction des animations, +7 clés de thèmes par fichier.
- **Budget de performance** (`artifacts/perf-437-final.log`, binaire release
  4.3.7, VM partagée, pire des trois essais par scénario) : les 11 scénarios
  passent. `realistic` 2,55 ms / p95 3,49 ms / conversion 2,09 ms / 59,6 Mo ;
  `mygames` 2,65 ms / 33,9 Mo ; `home` 2,09 ms / 39,8 Mo ; `library` 3,05 ms /
  45,9 Mo ; `detail` 3,06 ms / 43,4 Mo ; `customize` 6,46 ms / 39,8 Mo ;
  `storage` 1,69 ms / 30,4 Mo ; `scroll-storage` 2,25 ms / 30,8 Mo ; `crash`
  2,06 ms / 39,2 Mo ; `scroll-crash` 2,13 ms / 39,1 Mo ; `themes` 2,61 ms /
  p95 4,21 ms / 30,3 Mo.
- **Pic RSS `realistic`** : 58,9–59,7 Mo sur 12 essais au calme avec les
  visuels de démo (`artifacts/perf-437-realistic-art.log`), 53,2–54,3 Mo sur
  6 essais sans visuels ; sous le garde-fou 61 Mo.
- **CI** : workflows lancés sur le commit tagué et sur `main` après
  publication ; résultats reportés dans la section Publication.

## Limites et risques restants

- La somme SHA-256 de l'archive AUR n'existe pas avant la construction de la
  release : le tag porte la somme `LICENSE` réelle et `SKIP` pour l'archive ;
  `tools/update-aur-checksums.sh 4.3.7` la remplit depuis `main` après
  publication et `check-version.sh` refuse `SKIP` dès que `main` avance après
  le tag. AUR et Flathub ne sont pas publiés par ce dépôt ; rien n'est soumis.
- Scaling fractionnaire : canvas logique agrandi (flou possible à 1,25×/1,5×) ;
  damage Wayland par tuiles issues du diff de tampons (16 rectangles max),
  damage X11 par sous-rectangle ; X11 vsync/Present non ajouté (pas de serveur
  X avec Present dans le conteneur pour le vérifier).
- Capture globale Wayland : désactivée dans les réglages, à configurer dans le
  compositeur.
- Aucun serveur graphique, outil Flatpak, outil AUR ni minisign dans le
  conteneur : l'interface n'a pas été cliquée en direct (tests unitaires et
  rendus hors écran), la fumée Wayland et la construction Flatpak sont
  couvertes par les workflows CI sur le commit tagué.

## Publication

Section complétée après la publication de la release GitHub (tag, heure,
run du workflow `release`, assets et sommes, sommes AUR, commit
post-publication).
