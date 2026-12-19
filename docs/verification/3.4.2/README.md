# Vérification de Quark 3.4.2

Date : 2026-12-19.

## Modifications vérifiées

- **Recherche AstralGames.** Le driver lit l'identifiant de l'action Next.js
  `searchGames` dans les chunks JavaScript de la page de recherche, le garde en
  cache et réessaie une fois si l'action a expiré (404 ou réponse vide).
  L'identifiant `60e8fdb341dbe49acaed72c181bc2b9b1b94a70d03` reste en repli si
  la lecture échoue. Les en-têtes navigateur sont envoyés ; le timeout, la
  validation d'URL et le format des résultats sont inchangés.
- **Tests unitaires AstralGames.** Lecture de l'action, lecture des chunks,
  en-têtes navigateur et format RSC : 4 tests verts.
- **Version 3.4.2.** Cargo, Tauri, les lockfiles, le metainfo, l'AUR, le README
  et le site utilisent la même version.
- **Fenêtre Nouveautés.** Le texte des six langues annonce la 3.4.2.
- **Flatpak.** Le manifeste pointe sur le commit de fusion `9ae17b8`, qui
  contient le metainfo final et la mise à jour de `main` ; `./tools/check-flatpak.sh`
  passe.

## Recherche en direct (2026-12-19)

| Site | Requête | Résultat |
| --- | --- | --- |
| AstralGames | `balatro` | 3 résultats (`Balatro`, …) avec l'action lue dans les chunks ; ancien identifiant : HTTP 404 « Server action not found. » |
| AstralGames | `Baldur's Gate 3` | 1 résultat (`Baldur's Gate 3`) |
| AnkerGames | `balatro`, `Baldur's Gate 3` | `balatro` : résultats ; `Baldur's Gate 3` : 0 résultat |
| Kryoto | `balatro`, `Baldur's Gate 3` | résultats dans les deux cas |
| ZeiGames | `elden ring` | résultats |
| scene.cat | `elden ring` | résultats |
| GameBounty | — | HTTP 403 : le site exige un User-Agent ; driver non modifié |
| Online-Fix | — | HTTP 403 Cloudflare depuis la VM ; non vérifiable ici |

AstralGames est derrière Cloudflare : depuis la VM, `curl` et `reqwest` reçoivent
HTTP 403. Le scénario page + chunks + POST a été vérifié avec `curl_cffi`
(empreinte Chrome). GameBounty et Online-Fix n'ont pas pu être vérifiés dans ces
conditions.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `cargo fmt --all --check` et fmt Tauri | OK |
| Clippy workspace et Tauri (`-D warnings`) | OK |
| `cargo test --locked` | 605 réussis, 5 ignorés ; flux critiques : 2 réussis |
| `cargo test --manifest-path quark-tauri/Cargo.toml --locked` | 45 réussis, 1 ignoré |
| `for f in quark-tauri/ui/*.js; do node --check "$f"; done` | OK |
| `node --test ui-tests/*.test.mjs` | 112 verts |
| `tools/check-version.sh` | `Version alignée : 3.4.2` |
| `tools/check-flatpak.sh` | OK ; `desktop-file-validate` et `appstreamcli` OK ; `flatpak-builder-lint` absent localement, exécuté par la CI |
| Build Tauri debug | OK ; `--version` = `Quark 3.4.2`, `--help` liste `--demo` |
| Lancement `--demo` sous Xvfb | processus vivant, fenêtre rendue (capture XWD) |
| `tools/ui-screenshots.sh` | 11 captures produites ; écart local de 1 772 à 24 339 pixels (tolérance de canal 32) dû à la pile WebKitGTK/polices ; le job visuel CI est vert sur `c7264ac` |
| CI GitHub Actions sur `c7264ac` | Rust, flatpak, visual, perf, pages et wiki verts |
| Workflow `release` sur `v3.4.2` | vert ; release publiée avec 12 assets (archive, AppImage, `.deb`, Flatpak, sommes et signatures), sommes sha256 vérifiées |
| `tools/update-aur-checksums.sh 3.4.2` | sommes du paquet AUR mises à jour depuis la release (archive `524b152d…`) |

## Contrôle de la release publiée (2026-12-19)

Release GitHub `v3.4.2` (publiée le 2026-12-19 à 17:30 UTC, non brouillon,
non pré-release) : 12 assets téléchargés depuis GitHub.

| Contrôle | Résultat |
| --- | --- |
| `sha256sum -c *.sha256` | 4/4 OK (archive, AppImage, `.deb`, Flatpak) |
| Signature minisign (outil 0.12 au commit `b85e15d`, clé `assets/minisign.pub`) | 4/4 OK |
| Archive `.tar.gz` extraite, `quark --version` | `Quark 3.4.2` |
| `.deb` : `Package: quark`, `Version: 3.4.2`, `Architecture: amd64` ; binaire extrait `--version` | `Quark 3.4.2` |
| AppImage (`chmod +x`, `APPIMAGE_EXTRACT_AND_RUN=1 --version`) | `Quark 3.4.2` |
| Lancement de l'archive avec `--demo` sous Xvfb 1360x860 | processus vivant, fenêtre `Quark` 1360x860 créée, capture rendue (interface complète) |
| Flatpak | signature et somme vérifiées ; bundle non installé ni lancé (Flatpak absent de la VM) |

Note : dans l'environnement de vérification sans Wine/PulseAudio, le bandeau
« Dépendances système manquantes » s'affiche ; c'est attendu hors machine
équipée. Le test `--demo` a servi le WebKitGTK du sysroot local (2.52.6), avec
un lien local pour le chemin des processus WebKit.

## Contrôles manuels restants

### Sur ma machine (comptes et sessions réelles)

1. **Comptes Epic et GOG.** Dans **Réglages → Boutiques & outils**, connecter un
   compte Epic et un compte GOG, vérifier que la bibliothèque se remplit,
   installer un jeu de chaque boutique, lancer le jeu, puis déconnecter chaque
   compte et vérifier qu'aucune session (`gogdl-auth.json`) ne reste.
2. **Sauvegardes cloud, conflit réel.** Synchroniser un jeu sur deux machines,
   modifier la sauvegarde locale sur l'une et la sauvegarde cloud sur l'autre,
   lancer la synchro et vérifier le choix proposé, la création des instantanés
   et la restauration depuis l'onglet **Sauvegardes**.
3. **Succès GOG.** Ouvrir un jeu GOG qui a des succès, vérifier la liste et le
   déblocage après une action en jeu.
4. **Temps de jeu boutique GOG.** Ouvrir la fiche d'un jeu GOG installé et
   vérifier la ligne **Temps de jeu boutique** avec un profil public, puis avec
   un profil privé (la lecture doit répondre dans les deux cas).
5. **Jeu GOG imbriqué.** Installer et lancer un jeu GOG dont le dossier publié
   est imbriqué (par exemple `Pack/Jeu`).
6. **Session graphique réelle.** Lancer Quark dans une vraie session
   X11/Wayland, vérifier l'affichage, les polices et les actions de la fenêtre.
7. **Recherche de sites dans l'interface.** Avec l'extension officielle à jour
   (manifeste 2.0.0 sur Quark 3.5.0), vérifier AstralGames, AnkerGames,
   GameBounty et Online-Fix depuis une connexion grand public, hors VM bloquée
   par Cloudflare ; vérifier aussi le message de vérification de scene.cat.
8. **Release publiée.** Installer l'AppImage, le `.deb` ou le Flatpak sur une
   machine réelle et vérifier le lancement, la mise à jour et les signatures
   minisign avec `minisign -V -p assets/minisign.pub -m <fichier>`.
