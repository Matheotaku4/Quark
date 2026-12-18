# Vérification de Quark 3.4.1

Date : 2026-12-18.

## Modifications vérifiées

- **Version 3.4.1.** Cargo, Tauri, les lockfiles, le metainfo, l'AUR, le README
  et le site utilisent la même version.
- **Documentation.** Le README ne répète plus les éléments de la 3.3.2 dans la
  section 3.4.0 ; le guide Flatpak décrit les pins sur `main`.
- **Traductions.** Les clés inutilisées `x.soon` et `x.soonBody` sont retirées
  des six catalogues.
- **Outils.** `tools/bump-version.sh` garde les notes des anciennes versions du
  README. `tools/bump-version.sh` et `tools/update-aur-checksums.sh` mettent à
  jour `pkgver` et `pkgrel` dans `.SRCINFO` malgré la tabulation.
- **Fenêtre Nouveautés.** Le texte des six langues annonce la 3.4.1.
- **Flatpak.** Le manifeste pointe sur le commit B qui contient le metainfo
  final ; `./tools/check-flatpak.sh` passe.

## Résultats automatiques

| Commande | Résultat |
| --- | --- |
| `for f in quark-tauri/ui/*.js; do node --check "$f"; done` | OK |
| `node --test ui-tests/*.test.mjs` | 111 verts |
| `tools/check-version.sh` | `Version alignée : 3.4.1` |
| `tools/check-flatpak.sh` | OK (contrôles Python natifs) |
| CI GitHub Actions sur `9280d42` | Rust, flatpak, visual et perf verts |
| Workflow `release` sur `v3.4.1` | vert ; release publiée avec archive, AppImage, `.deb`, Flatpak et leurs sommes et signatures |
| `tools/update-aur-checksums.sh 3.4.1` | sommes du paquet AUR mises à jour depuis la release |

Les validateurs `desktop-file-validate`, `appstreamcli`, `flatpak-builder-lint`
et PyYAML ne sont pas installés dans l'environnement de rédaction ; la CI
GitHub Actions les exécute sur le runner Flatpak.

## Contrôles manuels restants

1. Connecter un compte Epic et un compte GOG dans **Réglages → Boutiques &
   outils**, puis vérifier bibliothèque, installation et déconnexion.
2. Synchroniser les sauvegardes cloud sur deux machines avec un vrai conflit et
   vérifier le choix proposé.
3. Ouvrir un jeu GOG avec des succès et vérifier la liste et le déblocage.
4. Vérifier **Temps de jeu boutique** sur un jeu GOG avec un profil public puis
   privé.
5. Installer et lancer un jeu GOG dont le dossier publié est imbriqué.
6. Lancer Quark avec une vraie session graphique et vérifier l'interface.
7. Lancer `cargo tauri build` pour produire les paquets AppImage et `.deb` ; la
   CI de release le fait sur le tag.

Ces contrôles demandent des comptes réels, une manette ou un serveur graphique
et n'ont pas été exécutés dans l'environnement de rédaction.
