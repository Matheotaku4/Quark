# Vérification de Quark 2.3.2

Date : 2026-12-05.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all -- --check` | OK |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | OK |
| `cargo test --workspace --locked` | 413 verts, 3 ignorés |
| `cargo fmt --manifest-path quark-tauri/Cargo.toml --check` | OK |
| `cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings` | OK |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 17 verts |
| `node --check quark-tauri/ui/*.js` | OK |
| `node --test ui-tests/*.test.mjs` | 12 verts |
| `cargo tauri build --bundles appimage` | AppImage x86_64 |
| `tools/check-version.sh` | `Version alignée : 2.3.2` |

## Tests ajoutés

- `net::tests::les_adresses_ipv6_mappees_suivent_les_regles_ipv4`.
- `proton::tests::un_numero_de_version_absurde_sature_au_lieu_de_deborder`.
- `providers::itch::tests::une_taille_decompressee_excessive_est_refusee`.
- `providers::gog_library::tests::le_total_des_succes_gog_suit_les_lignes_retournees`.
- `i18n` : compteur `Bibliothèque : 12 jeux`.
- `artwork` : JPEG et WebP tronqués.
- `update::tests` : sélection AppImage/archive, détection de `APPIMAGE` et
  nettoyage des anciennes AppImages.

## Contrôles manuels restants

1. Ouvrir « Ajouter un jeu » et vérifier que seuls le nom, l'exécutable et les
   arguments sont visibles, avec l'exemple gris dans les arguments.
2. Choisir une fiche Steam, cliquer sur `Suivant`, puis `Ajouter` : les
   métadonnées doivent être enregistrées et les illustrations proposées.
3. Installer une archive itch.io volumineuse et vérifier que l'extraction
   s'arrête proprement au-delà des plafonds.
4. Lancer l'AppImage 2.3.2, publier une version de test plus récente et vérifier
   que la mise à jour remplace bien le fichier `.AppImage` puis redémarre.
