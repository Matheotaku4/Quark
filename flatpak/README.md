# Flatpak et Flathub

État : recette prête et vérifiée localement, **aucune demande Flathub n'a été
soumise**. La soumission reste à faire par le mainteneur.

## Fichiers

- `io.github.matheotaku4.quark.yml` : recette Flathub, compilation complète
  depuis la source avec GNOME 51 et l'extension Rust stable.
- `cargo-sources.json` : dépendances Cargo du binaire Tauri, générées depuis
  `quark-tauri/Cargo.lock` pour un build hors ligne.
- `flathub.json` : architectures publiées (`x86_64` seulement pour l'instant).
- `io.github.matheotaku4.quark.metainfo.xml` : fiche du magasin (description,
  captures anglaises, notes de version 3.4.0).
- `io.github.matheotaku4.quark.desktop` et `assets/quark.png` : lanceur et icône
  installés par la recette.
- `io.github.matheotaku4.quark.bundle.yml` : ancien manifeste du bundle GitHub
  (binaire précompilé), utilisé par `.github/workflows/release.yml`. Il ne sert
  pas à Flathub.

Les captures anglaises sont dans `assets/screenshots/en/`. Elles sont produites
par le workflow `visual` (step « Captures anglaises pour Flathub », artefact
`store-screenshots`) via `tools/flathub-screenshots.sh` : capture Xvfb en anglais
puis mise en forme par `tools/store-screenshots.py` (1000x680, coins arrondis et
ombre portée, conformément aux règles Flathub). Cette mise en forme demande
Pillow (`python3-pil` ou `pip install pillow`).

## Vérifications locales

```bash
./tools/check-flatpak.sh
```

Le script vérifie le manifeste, la cohérence de `cargo-sources.json` avec
`quark-tauri/Cargo.lock` (crates.io, sha256, paquet git epicdl), le metainfo,
le desktop, l'icône, les captures et le commit source épinglé. Il lance aussi
`desktop-file-validate` et `appstreamcli validate --no-net --strict` s'ils sont
dans le `PATH`. Sans PyYAML, il fait les contrôles textuels du manifeste.

Le workflow GitHub Actions `flatpak` (`.github/workflows/flatpak.yml`) construit
la recette sur un runner Ubuntu équipé de Flatpak, avec `flatpak-builder` fourni
par `org.flatpak.Builder`, puis lance `flatpak-builder-lint` sur le manifeste, le
metainfo, le dossier de build et le dépôt OSTree. Il tourne sur les pull requests
et les pushes vers `main` et `release/**`.

Les mêmes contrôles en local, avec Flatpak et `org.flatpak.Builder` installés :

```bash
flatpak remote-add --user --if-not-exists flathub \
  https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y flathub \
  org.gnome.Platform//51 org.gnome.Sdk//51 \
  org.freedesktop.Sdk.Extension.rust-stable//26.08 org.flatpak.Builder
flatpak run --command=flatpak-builder-lint org.flatpak.Builder \
  manifest flatpak/io.github.matheotaku4.quark.yml
flatpak run --command=flatpak-builder-lint org.flatpak.Builder \
  appstream flatpak/io.github.matheotaku4.quark.metainfo.xml
dbus-run-session -- flatpak run org.flatpak.Builder \
  --force-clean --user --disable-rofiles-fuse \
  --mirror-screenshots-url=https://dl.flathub.org/media \
  --compose-url-policy=full --repo=repo builddir \
  flatpak/io.github.matheotaku4.quark.yml
flatpak run --command=flatpak-builder-lint org.flatpak.Builder \
  builddir builddir
flatpak run --command=flatpak-builder-lint org.flatpak.Builder repo repo
```

`flatpak-builder-lint` n'est pas disponible nativement sur toutes les
distributions. Sur une machine sans Flatpak, utiliser le bac à sable
`org.flatpak.Builder` ou le workflow `flatpak` de la CI.

## Mise à jour à chaque release

1. `./tools/bump-version.sh X.Y.Z` met à jour Cargo, Tauri, les lockfiles, l'AUR,
   le README, le site et la première release du metainfo (version et date).
   Compléter les notes de version dans le metainfo.
2. Si `quark-tauri/Cargo.lock` a changé, régénérer les sources Cargo :

   ```bash
   PATH=/tmp/flatpak-venv/bin:$PATH ./tools/update-flathub-sources.sh
   ```

   Le script télécharge `flatpak-cargo-generator.py` à un commit fixé
   (dépôt `flatpak/flatpak-builder-tools`) et demande `aiohttp`, `PyYAML` et
   `tomlkit`.
3. Si l'interface a changé, récupérer l'artefact `store-screenshots` du
   workflow `visual`, remplacer les PNG de `assets/screenshots/en/`, committer
   les captures (commit C), puis mettre les URLs du metainfo sur le hash de C.
4. Committer les métadonnées finales (commit B), puis remplacer `commit:` dans
   le manifeste par le hash complet de B (commit P). Pousser B et P ensemble
   pour que la CI ne tourne que sur P, et lancer `./tools/check-flatpak.sh`.

Le commit source du manifeste doit contenir le metainfo et le desktop finaux,
ainsi que le `Cargo.lock` utilisé pour `cargo-sources.json`.

## Soumission Flathub (à faire par le mainteneur)

Ne pas recopier le metainfo, le desktop ni l'icône dans le dépôt Flathub :
Flathub exige des métadonnées intégrées en amont. La PR de soumission ne
contient que le manifeste, `cargo-sources.json` et `flathub.json`, à la racine.

Les pins actuels pointent sur des commits de la branche de PR #52
(`feat/ui-guard-and-aur`), pas encore fusionnée dans `main`. Avant d'ouvrir la
PR Flathub, fusionner #52 dans `main`, puis ré-épingler les URLs des captures et
le commit source sur des commits de `main` (ou vérifier que les hash restent
accessibles) et relancer `./tools/check-flatpak.sh`.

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
     `--socket=pulseaudio` : interface Tauri et audio ;
   - `--talk-name=org.freedesktop.Notifications` et
     `org.kde.StatusNotifierWatcher` : notifications et icône de zone de
     notification.

Après fusion, l'application est publiée sur Flathub. Mettre alors à jour le
README et le wiki pour proposer `flatpak install flathub
io.github.matheotaku4.quark` ; ces instructions ne doivent pas être annoncées
avant la publication.
