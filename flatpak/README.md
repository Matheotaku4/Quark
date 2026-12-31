# Flatpak et Flathub

État : recette prête et vérifiée localement, **aucune demande Flathub n'a été
soumise**. La soumission reste à faire par le mainteneur.

## Fichiers

- `io.github.matheotaku4.quark.yml` : recette Flathub, compilation complète
  depuis la source avec GNOME 51 et l'extension Rust stable.
- `cargo-sources.json` : dépendances Cargo de l'application native, générées
  depuis `quark/Cargo.lock` pour un build hors ligne (le cœur `quark-core` est
  compilé depuis les sources du dépôt, sans archive).
- `flathub.json` : architectures publiées (`x86_64` seulement pour l'instant).
- `io.github.matheotaku4.quark.metainfo.xml` : fiche du magasin (description,
  captures anglaises, notes de version de la dernière release).
- `io.github.matheotaku4.quark.desktop` et `assets/quark.png` : lanceur et icône
  installés par la recette.
- `io.github.matheotaku4.quark.bundle.yml` : manifeste du bundle GitHub
  (binaire précompilé), utilisé par `.github/workflows/release.yml`. Il ne sert
  pas à Flathub. Il utilise le même runtime GNOME 51 que la recette source ;
  `tools/check-flatpak.sh` refuse un runtime différent entre les deux.

Quark charge GStreamer à l'exécution quand il est présent (lecture des
bandes-annonces MP4/WebM/HLS). Le runtime GNOME 51 fournit les bibliothèques
GStreamer de base ; sans elles, l'onglet Média affiche un message
d'indisponibilité et un bouton vers la page Steam/RAWG, sans planter.

Les captures anglaises sont dans `assets/screenshots/en/` (`home.png` par
defaut, `bigpicture.png`, `store.png`, `settings.png`, `settings-themes.png`,
`settings-crash.png`). Elles sont rendues hors écran en mode démo avec
`quark --width 1000 --height 680 --render <vue> <fichier.png>` (mêmes vues que
`tools/visual-captures.sh`) : galerie de thèmes, Crash Doctor et réglages
actuels, en 1000x680 conformément aux règles Flathub. Leurs URL dans le
metainfo pointent sur un commit fixe (pas sur le tag) : elles restent valides
sans attendre la création du tag. Ce commit des captures peut différer du
commit de contenu épinglé dans le manifeste.

## Vérifications locales

```bash
./tools/check-flatpak.sh
```

Le script vérifie le manifeste, le runtime identique entre la recette source et
le bundle, la cohérence de `cargo-sources.json` avec `quark/Cargo.lock`
(crates.io, sha256, paquet git epicdl), le metainfo, le desktop (clés
identiques à `assets/quark.desktop`, hors icône), l'icône, les captures et le
commit source épinglé. L'équivalence est complète : **tout** l'arbre de build
tracé du commit épinglé (hors manifeste, documentation, site, wiki, paquets,
CI et fuzz) doit être identique octet pour octet à la copie locale et au tag
`v<version>` ; un fichier ajouté ou modifié hors de ces exclusions fait
échouer le contrôle. Sans PyYAML, il fait les contrôles textuels du manifeste.
Il lance aussi `desktop-file-validate`, `appstreamcli validate --no-net
--strict` et `flatpak-builder-lint` s'ils sont dans le `PATH`.

Le workflow GitHub Actions `flatpak` (`.github/workflows/flatpak.yml`) lance
`./tools/check-flatpak.sh`, construit la recette sur un runner Ubuntu 24.04
équipé de Flatpak, avec `flatpak-builder` fourni par `org.flatpak.Builder`, puis
lance `flatpak-builder-lint` sur le manifeste, le metainfo, le dossier de build
et le dépôt OSTree. Sur une branche ou une pull request, le workflow génère
`flatpak/ci-current.yml` (non versionné) : la source git épinglée y devient une
source `dir` locale, et c'est donc le code courant qui est compilé et testé.
Sur un tag `v*`, la recette publiée est construite telle quelle avec son
commit épinglé. Il tourne sur les pull requests, les pushes vers `main` et
`release/**` et les tags de release `v*` (comme `rust.yml` et `perf.yml`, pour
que chaque tag relance fumée Wayland, budget de performance et recette Flatpak).

## Lockfiles

Le dépôt a trois workspaces Cargo et trois lockfiles : `quark/Cargo.lock` est
celui des binaires de release et de `cargo-sources.json` ; le `Cargo.lock`
racine couvre le cœur seul (tests, Clippy, fuzz) et `fuzz/Cargo.lock` couvre
les cibles de fuzz. Leurs versions de dépendances peuvent différer ; chaque
construction utilise son propre fichier `--locked`. Voir
[`docs/optional-dependencies.md`](../docs/optional-dependencies.md).

## App-id Wayland et icône dans le dock

Hors Flatpak, Quark envoie `quark` comme `xdg_toplevel.app_id`
(`quark/src/wayland.rs`). Le lanceur natif installe `quark.desktop` (nom du
fichier = `quark`, `Icon=quark`, `StartupWMClass=quark`) et l'icône
`hicolor/512x512/apps/quark.png` : l'association est cohérente pour l'archive,
le `.deb`, l'AUR et l'AppImage. La recette Flatpak installe
`io.github.matheotaku4.quark.desktop` (`Icon=io.github.matheotaku4.quark`,
`StartupWMClass=quark`) et l'icône `io.github.matheotaku4.quark.png`. Sous
Flatpak (`FLATPAK_ID` défini), l'app_id Wayland envoyé est `FLATPAK_ID`
(`io.github.matheotaku4.quark`) pour que le dock et le lanceur associent la
fenêtre à l'application Flatpak. Aucun Flatpak n'étant installé dans
l'environnement de vérification local, ce point est couvert par le code et
reste à confirmer à l'écran sur une session GNOME ou KDE avec le bundle.

## Mise à jour à chaque release

1. `./tools/bump-version.sh X.Y.Z` met à jour Cargo, les lockfiles, l'AUR
   (`.SRCINFO`, `source=`, somme `LICENSE` réelle et somme de l'archive en
   `SKIP`), le README, le site et ajoute une nouvelle entrée `<release>` datée
   du jour en tête du metainfo, sans toucher à l'historique. Compléter les
   notes de version dans le metainfo.
2. Si `quark/Cargo.lock` a changé, régénérer les sources Cargo :

   ```bash
   PATH=/tmp/flatpak-venv/bin:$PATH ./tools/update-flathub-sources.sh
   ```

   Le script télécharge `flatpak-cargo-generator.py` à un commit fixé
   (dépôt `flatpak/flatpak-builder-tools`) et demande `aiohttp`, `PyYAML` et
   `tomlkit`.
3. Si l'interface a changé, régénérer les captures anglaises en 1000x680
   (`quark --width 1000 --height 680 --render <vue> <png>`), remplacer les PNG
   de `assets/screenshots/en/`. Les URLs du metainfo pointent sur le tag
   `v<version>`.
4. Committer les métadonnées finales, puis remplacer `commit:` dans le
   manifeste par le hash complet de ce commit (l'épinglage fait l'objet d'un
   commit séparé). Lancer `./tools/check-flatpak.sh` : une fois le tag créé, il
   exige que le commit épinglé soit un ancêtre du tag et que les fichiers de
   build soient identiques entre les deux.

Le commit source du manifeste doit contenir le metainfo et le desktop finaux,
ainsi que le `Cargo.lock` utilisé pour `cargo-sources.json`.

## Soumission Flathub (à faire par le mainteneur)

Ne pas recopier le metainfo, le desktop ni l'icône dans le dépôt Flathub :
Flathub exige des métadonnées intégrées en amont. La PR de soumission ne
contient que le manifeste, `cargo-sources.json` et `flathub.json`, à la racine.

1. Forker `flathub/flathub` sans cocher « Copy the master branch only ».
2. Créer une branche depuis `new-pr` : `git checkout -b quark new-pr`.
3. Copier `flatpak/io.github.matheotaku4.quark.yml` en
   `io.github.matheotaku4.quark.yml`, `flatpak/cargo-sources.json` et
   `flatpak/flathub.json` à la racine. Committer et pousser.
4. Ouvrir la PR contre la branche de base `new-pr`, titre
   `Add io.github.matheotaku4.quark`, sans retirer le modèle de PR.
5. Dans la description, justifier les permissions :
   - `--filesystem=host` : jeux, préfixes Wine et bibliothèques Steam hors du
     dossier personnel (disques externes) ;
   - `--device=all` : manettes et accès GPU pour les jeux lancés ;
   - `--share=network` : boutiques, métadonnées, mises à jour, sauvegardes cloud ;
   - `--share=ipc`, `--socket=wayland`, `--socket=fallback-x11`,
     `--socket=pulseaudio` : interface native et audio ;
   - `--talk-name=org.freedesktop.Notifications` et
     `org.kde.StatusNotifierWatcher` : notifications et icône de zone de
     notification.

Après fusion, l'application est publiée sur Flathub. Mettre alors à jour le
README et le wiki pour proposer `flatpak install flathub
io.github.matheotaku4.quark` ; ces instructions ne doivent pas être annoncées
avant la publication.
