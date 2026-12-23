# Audit Quark 3.7.2 — overlay FPS, FPS moyens et sélecteurs

Date : 2026-12-23. Base : branche `main` au commit `5ae9e5e` (3.7.1
publiée). La version 3.7.1 et son tag ne sont pas modifiés. Un seul audit
indépendant a été exécuté sur les changements non commités après les premiers
contrôles locaux ; ses constats utiles ont été corrigés avant le commit de
version, puis revérifiés.

## Périmètre

- Overlay FPS global construit sur MangoHud (`fps_only`, 16 px par défaut,
  activé par défaut, bascule F8), réglable dans **Paramètres → Valeurs par
  défaut → Overlay FPS** (`src/fps.rs`, `src/config/settings.rs`,
  `src/proton.rs`, `quark-tauri/src/launch.rs`).
- Moyenne des FPS par session (`PlaySession.fps_avg`), moyenne pondérée par
  durée (`Game::average_fps`), affichage **FPS moyens** dans l'Aperçu et
  `GameDto.fpsAvg` (`src/config/types.rs`, `src/config/game.rs`,
  `quark-tauri/src/main.rs`, `quark-tauri/src/fixtures.rs`,
  `quark-tauri/ui/library.js`).
- Pied de la bibliothèque en grille égale avec **+** centré et sélecteurs
  **Trier par** / **Regrouper par** de même taille, sélection au clic ou par
  clic maintenu puis relâché, clavier et accessibilité
  (`quark-tauri/ui/index.html`, `styles.css`, `core.js`, `library.js`,
  `app.js`, `settings.js`).
- Traductions six langues, tests, captures de référence, documentation et
  préparation de publication 3.7.2.

## Constats de l'audit et corrections

| # | Gravité | Module | Constat | Correction |
| --- | --- | --- | --- | --- |
| 1 | HIGH | `src/proton.rs` | Avec les options MangoHud d'un jeu **et** une variable `MANGOHUD_CONFIG` du joueur, l'overlay modifiait la première entrée (celle du joueur) au lieu de la dernière (celle de Quark, qui gagne à l'exécution) : le journal n'était pas activé et la configuration du joueur était modifiée en mémoire. | La configuration Quark est ciblée par la fin (`iter_mut().rev()`) ; une variable `MANGOHUD_CONFIG` seule désactive toujours l'overlay. Deux tests de régression ajoutés. |
| 2 | MEDIUM | `src/config/game.rs` | `average_fps` additionnait les durées sans saturation : un profil importé avec `secs: u64::MAX` et `fps_avg` pouvait déborder en mode debug. | `saturating_add` et test avec deux sessions `u64::MAX` et moyenne FPS. |
| 3 | MEDIUM | documentation | Les notes annonçaient une reprise de la moyenne après interruption et un overlay OpenGL natif. En réalité, un arrêt brutal perd la moyenne et `MANGOHUD=1` n'active que la couche Vulkan implicite (OpenGL/wined3d demandent le wrapper `mangohud`). | Notes de version, README, wiki et CHANGELOG corrigés : fin normale de session uniquement, couche Vulkan implicite et limites OpenGL/Steam explicités. |
| 4 | MEDIUM | `Cargo.lock`, `deny.toml` | L'audit des dépendances échouait sur `ammonia 4.2.6` (RUSTSEC-2026-0716, balises `math`/`set` avec `href`). Quark n'autorise ni `math` ni `set`, mais la CI exécute `cargo deny check`. | Mise à jour de patch vers `ammonia 4.2.7` dans les deux lockfiles ; `cargo deny check` redevient vert (advisories, bans, licenses, sources). |
| 5 | LOW | `core.js`, `library.js`, `index.html` | Les options `role="option"` n'étaient pas annoncées au clavier. | Boutons en `role="combobox"`, `aria-activedescendant` mis à jour avec l'option en surbrillance et identifiants d'options. |

Aucun constat **CRITICAL** n'a été trouvé. Le seul **HIGH** (précédence
`MANGOHUD_CONFIG`) est corrigé et couvert par un test de régression.

## Constats de qualité non bloquants

- Le contrôleur des sélecteurs reste partagé entre `core.js` (état et
  événements) et `library.js` (rendu et libellés) ; il pourrait vivre dans un
  module dédié lors d'une prochaine refonte.
- La fin de session (`finish_session` puis `record_session_with_fps`) est
  répétée dans le moniteur, `finalize_sessions` et la CLI ; chaque chemin est
  couvert par compilation et revue, sans helper commun pour l'instant.
- Les huit ancres de position sont listées dans `FpsOverlayOptions::POSITIONS`
  et dans la carte de réglages ; un test de cohérence pourra les relier.
- Les tests JavaScript de cette version restent principalement statiques, en
  plus d'un exercice du contrôleur en DOM simulé lors de l'audit ; aucun
  WebKitGTK réel ni jeu MangoHud réel n'a été lancé.

## Vérifications

Voir `docs/verification/3.7.2/README.md` pour les commandes, résultats et
limites. Les tests locaux couvrent : valeurs par défaut et validation de
l'overlay, injection et précédence MangoHud, lecture CSV (journal principal,
résumé, plusieurs journaux, lignes invalides), nettoyage, moyenne pondérée et
saturation, sélecteurs (clic, clic maintenu + relâcher, clavier, fermeture),
traductions six langues et captures de référence.

## Risques restants et limites

- L'overlay n'a pas été observé dans un vrai jeu avec le paquet `mangohud`
  installé : la configuration et le format CSV suivent la documentation et le
  code amont, et les tests vérifient l'environnement et le parsing.
- Les jeux lancés directement par Steam ne reçoivent pas l'overlay de Quark ;
  les jeux OpenGL natifs et wined3d demandent le wrapper `mangohud`.
- Après un arrêt brutal de Quark ou de la machine, la moyenne de la session en
  cours est perdue ; les journaux temporaires sont supprimés au prochain
  lancement du jeu.
- La moyenne MangoHud est échantillonnée une fois par seconde, pas calculée
  image par image.
- Les tests et builds ont été réalisés dans un conteneur Linux x86_64
  (Ubuntu 24.04) ; autres distributions, SteamOS/Deck réel, Wayland/X11 réel
  et vrais comptes de boutiques non exécutés.
