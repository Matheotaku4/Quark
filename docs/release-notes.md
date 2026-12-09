# Quark 2.4.10 — gestionnaire Proton et correctif ProtonFixes

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Gestionnaire Proton

- **Quatre builds au même endroit.** Le bouton en forme de verre de vin, à
  gauche du changement de vue, ouvre le gestionnaire. Il installe, met à jour et
  supprime Proton, Proton Experimental, CachyOS latest et GE-Proton latest.
- **Seuls les builds gérés sont proposés.** Les Proton trouvés dans Steam,
  Flatpak ou `compatibilitytools.d` ne remplissent plus la liste des runtimes.
  Les runtimes anti-triche restent détectés séparément.
- **Téléchargements contrôlés.** CachyOS et GE-Proton viennent de leurs releases
  GitHub x86_64 et sont vérifiés par SHA-256. Proton et Proton Experimental sont
  importés de Steam, ou téléchargés par SteamCMD si Steam ne les a pas.
- **Suppression sans perte de préfixe.** Supprimer un build ne touche pas aux
  préfixes des jeux. Un jeu qui pointait vers ce build retombe sur le choix
  automatique avec un avertissement.

## ProtonFixes

- **Plus de traceback au lancement.** ProtonFixes lit `SteamAppId` et
  `SteamGameId` avant de retomber sur les chiffres du chemin du préfixe. Quark
  transmet maintenant ces deux variables avec une valeur numérique, y compris
  quand le préfixe est sous `~/.local/share/quark/prefixes/`.

## Tests

- Les arguments et l'environnement Proton sont couverts : `SteamAppId` et
  `SteamGameId` numériques, valeur personnalisée non numérique remplacée.
- Les canaux, la sélection des assets x86_64, les noms Steam et l'extraction
  `.tar.xz` sont testés sans réseau.
- L'interface rend les quatre canaux et l'icône du gestionnaire.

## Vérifications

- `cargo test --locked` : 437 tests verts, 5 ignorés.
- `cargo test --manifest-path quark-tauri/Cargo.toml --locked` : 21 tests verts
  et 1 test de sécurité.
- `node --test ui-tests/*.test.mjs` : 54 tests verts.
- `cargo fmt --check` et `cargo clippy --all-targets --locked -- -D warnings`
  passent sur les deux crates.
- `tools/check-version.sh` confirme la version 2.4.10 partout.
