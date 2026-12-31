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
(crates.io, sha256, paquet git epicdl), le metainfo, le desktop, l'icône, les
captures et le commit source épinglé. Si le tag `v<version>` existe dans le
dépôt local, il vérifie aussi que le commit épinglé appartient à l'historique
du tag et que ses fichiers de build (lockfiles, Cargo.toml, licence, icône,
desktop, metainfo, `main.rs`, hors ligne `commit:` du manifeste) sont
identiques à ceux du tag ; sinon il l'indique en note. Il lance aussi `desktop-file-validate` et
`appstreamcli validate --no-net --strict` s'ils sont dans le `PATH`. Sans
PyYAML, il fait les contrôles textuels du manifeste.

Le workflow GitHub Actions `flatpak` (`.github/workflows/flatpak.yml`) lance
`./tools/check-flatpak.sh`, construit la recette sur un runner Ubuntu 24.04
équipé de Flatpak, avec `flatpak-builder` fourni par `org.flatpak.Builder`, puis
lance `flatpak-builder-lint` sur le manifeste, le metainfo, le dossier de build
et le dépôt OSTree. Il tourne sur les pull requests, les pushes vers `main` et
`release/**` et les tags de release `v*` (comme `rust.yml` et `perf.yml`, pour
que chaque tag relance fumée Wayland, budget de performance et recette Flatpak).

## App-id Wayland et icône dans le dock

Sous Wayland, Quark envoie `quark` comme `xdg_toplevel.app_id`
(`quark/src/wayland.rs`). Le lanceur natif installe `quark.desktop` (nom du
fichier = `quark`, `Icon=quark`, `StartupWMClass=quark`) et l'icône
`hicolor/512x512/apps/quark.png` : l'association est cohérente pour l'archive,
le `.deb`, l'AUR et l'AppImage. La recette Flatpak installe
`io.github.matheotaku4.quark.desktop` (`Icon=io.github.matheotaku4.quark`,
`StartupWMClass=quark`) et l'icône `io.github.matheotaku4.quark.png` : GNOME
Shell associe normalement une application Flatpak par l'app-id Flatpak du
processus (`io.github.matheotaku4.quark`), indépendamment de l'app-id Wayland.
Aucun Flatpak n'étant installé dans l'environnement de vérification, ce point
n'a pas pu être contrôlé à l'écran ; si le dock GNOME montre une icône
générique sous Flatpak, envoyer `FLATPAK_ID` comme app_id Wayland quand la
variable est définie est le correctif à appliquer.

## Mise à jour à chaque release

1. `./tools/bump-version.sh X.Y.Z` met à jour Cargo, les lockfiles, l'AUR
   (`.SRCINFO`, `source=` et sommes invalidées par `SKIP`), le README, le site
   et ajoute une nouvelle entrée `<release>` datée du jour en tête du metainfo,
   sans toucher à l'historique. Compléter les notes de version dans le
   metainfo.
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
