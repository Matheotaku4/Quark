# Vérification de Quark 4.0.1

Date : 2026-12-29 (vérification post-publication le 2026-12-30). Périmètre :
correctif du panic Wayland `wl_data_device.data_offer`, mise à jour de sécurité
`zbus` 5.19.2 / `zvariant` 5.15.2 (RUSTSEC-2026-0741), sommes AUR et alignement
documentaire. Environnement : conteneur Linux x86_64 (Ubuntu 24.04), Rust
1.101.0 ; aucun compositeur Wayland réel n'était disponible dans ce conteneur.

## Audit

Un audit indépendant unique `freebuff-auditor` a été exécuté avant les commits
de suivi. Constats utiles corrigés dans `18ce06b` : documentation et CI encore
alignées sur 3.7.x (README, README de `quark`, page d'accueil du wiki, recettes
Flatpak, workflows mentionnant `refonte-native`), exemple AUR resté en 4.0.0.

## Changements couverts

- **Wayland (`quark/src/wayland.rs`)** : spécialisation `event_created_child!`
  pour `wl_data_device::EVT_DATA_OFFER_OPCODE` → `wl_data_offer::WlDataOffer`
  avec données `()`. Test de régression
  `wl_data_device_cree_les_offres_sans_paniquer` qui appelle directement
  `event_created_child` sur l'opcode 0.
- **Sécurité** : `zbus` 5.19.2, `zvariant` 5.15.2, `zvariant_utils` 4.2.1 ;
  `flatpak/cargo-sources.json` régénéré avec `-t` ; manifeste Flatpak épinglé
  sur `6772912`.
- **Version 4.0.1** : `tools/bump-version.sh 4.0.1`, notes de version,
  CHANGELOG, metainfo (4.0.1 et 4.0.0), six langues de `whatsnew.body`, site,
  READMEs, puis épinglage Flatpak `97f1454`.

## Contrôles locaux exécutés

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et `cargo fmt --manifest-path quark/Cargo.toml --check` | verts |
| `cargo clippy --all-targets --all-features --locked -- -D warnings` | vert (cœur) |
| `cargo clippy --manifest-path quark/Cargo.toml --all-targets --locked -- -D warnings` | vert (application native) |
| `cargo test --locked` (cœur) | vert |
| `cargo test --manifest-path quark/Cargo.toml --locked` | 231 tests natifs verts, 1 ignoré (HLS réseau réel) |
| `(cd quark && cargo deny check)` | vert |
| `./tools/check-version.sh` | `Version alignée : 4.0.1` |
| `./tools/check-flatpak.sh` | vert |

## Publication

- Commit de version `404f4c5`, épinglage Flatpak `97f1454`, tag `v4.0.1`.
- Workflow `release` (run `52636432276`) vert, release publiée :
  https://github.com/Matheotaku4/Quark/releases/tag/v4.0.1 (« Latest », non
  brouillon, 12 assets).
- `sha256sum -c` : 4/4 OK (archive, `.deb`, AppImage, Flatpak).
- Signatures minisign vérifiées avec `assets/minisign.pub` (minisign 0.12) :
  les 4 signatures et leurs commentaires sont valides.
- `quark --version` : `Quark 4.0.1` pour l'archive extraite, le `.deb` installé,
  l'AppImage et le Flatpak (lancé par le workflow release).
- Sommes AUR `quark-bin` mises à jour depuis les assets publiés (`cd987a9`) :
  archive
  `9905163aaeea45c974940bd01a6f8a92b2210e16421dbd21068f3dd30b43117d`,
  `LICENSE`
  `a6efc91b3311f091838d344baac14cfb9ee46d46f17ac622f190f757e2e3a88b`.
- CI `main` verte sur `18ce06b` : Rust, flatpak, visual, perf, wiki.

## Limites et risques restants

- **Compositeur Wayland réel** : le panic n'a pas été rejoué sous weston ou un
  compositeur de bureau dans ce conteneur (ni weston ni `wl-clipboard`
  disponibles, pas de `sudo`). Le correctif est validé par le test de régression
  sur `event_created_child` et par la lecture du code `wayland-client` ; il reste
  à confirmer sur une session Wayland réelle. La suite 4.1 ajoute un test de
  fumée sous weston sans écran (`tools/wayland-smoke.sh`, job CI `wayland`).
- **AUR et Flathub** : recettes prêtes mais non publiées (compte AUR et
  soumission Flathub requis).
- **Jeu réel, GPU, Deck** : hors périmètre du conteneur.
- **Documentation** : la wiki `Troubleshooting` et `SECURITY.md` étaient encore
  décrites pour l'ancienne interface 3.x ; corrigées dans la suite 4.1.
