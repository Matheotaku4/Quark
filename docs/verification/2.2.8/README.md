# Vérification 2.2.8

## Demandes

1. Les valeurs par défaut d'un jeu ne s'appliquent plus aux jeux existants.
2. Une installation de boutique absente du disque est marquée désinstallée.
3. Le retrait d'un jeu peut supprimer son dossier, avec des garde-fous.
4. À l'ajout d'un jeu, Quark cherche les fiches Steam du même nom et remplit
   les métadonnées de celle qui est choisie.
5. La liste des jeux n'affiche plus la pastille de statut ; la fiche perd son
   menu de statut et le bouton Sites.
6. La comparaison des succès entre boutiques est retirée ; les succès restent
   triés par rareté.
7. Les images d'illustration proposées sont filtrées sur celles qui répondent.
8. Une synchronisation Steam importe les jeux repérés automatiquement, avec
   une barre de progression, puis complète les métadonnées.
9. **Choisir une image** répond vite et ne propose pas d'aperçu cassé.
10. Un jeu ajouté reçoit ses illustrations sans action.
11. Une installation GOG dont un exécutable secondaire manque reste installée
    et se désinstalle normalement.

## Contrôles exécutés

```text
$ cargo test --workspace --locked
test result: ok. 367 passed; 0 failed; 3 ignored
$ cargo fmt --all --check
(aucune sortie)
$ node --check quark-tauri/ui/*.js
(aucune sortie)
$ node --test ui-tests/*.test.mjs
ℹ tests 8
ℹ pass 8
ℹ fail 0
```

Tests ajoutés pour cette version :

- `config::tests::changer_un_defaut_ne_modifie_pas_un_jeu_existant`
- `config::tests::une_installation_de_boutique_absente_du_disque_est_desinstallee`
- `providers::operations::tests::supprimer_le_dossier_d_un_jeu_manuel`
- `artwork::tests::recherche_steam_retient_les_fiches_du_magasin`
- `artwork::tests::lier_une_fiche_steam_remplit_les_metadonnees_manquantes`
- `artwork::tests::probe_cached_ne_sonde_quune_fois_et_deduplique`
- `ui-tests/steam-search.test.mjs` (liste Steam, recherche vide, import
  automatique avec progression)

## Non vérifié ici

L'environnement de rédaction n'a ni GTK, ni WebKit, ni mpv, ni serveur X : la
couche Tauri ne compile pas et l'interface ne peut pas être lancée. Avant
publication, sur une machine de bureau :

```text
$ cargo check -p quark-tauri
$ cargo clippy --workspace --all-targets --locked -- -D warnings
$ cargo run -p quark -- --demo
```

Parcours à refaire à la main :

1. Ajouter un jeu, saisir un nom connu de Steam, choisir la fiche, vérifier
   l'AppID, l'éditeur, la date, les genres et les illustrations.
2. **Réglages du jeu → Données → Chercher sur Steam** sur un jeu existant.
3. Changer un défaut global, rouvrir un jeu existant : ses valeurs ne bougent
   pas ; le bouton **Défaut** les recopie.
4. Retirer un jeu avec et sans la case « Supprimer aussi le dossier ».
5. Synchroniser Steam : progression visible, jeux ajoutés, métadonnées
   complétées.
6. Désinstaller une jeu de boutique hors de Quark, redémarrer : il apparaît
   désinstallé.
