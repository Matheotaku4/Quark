#!/usr/bin/env bash
# Vérifie que les manifestes, les lockfiles et les paquets sont alignés sur
# la même version, que le paquet AUR pointe sur les bons assets et que ses
# sommes sont cohérentes avec le PKGBUILD.
set -euo pipefail
cd "$(dirname "$0")/.."
core="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
app="$(sed -n 's/^version = "\(.*\)"/\1/p' quark/Cargo.toml | head -1)"
dep="$(sed -n 's/^quark = { package = "quark-core", path = "\.\.", version = "\([^"]*\)" }.*$/\1/p' quark/Cargo.toml | head -1)"
lock_core="$(grep -A2 '^name = "quark-core"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
lock_app_core="$(grep -A2 '^name = "quark-core"$' quark/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
lock_app="$(grep -A2 '^name = "quark"$' quark/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
if [[ -z "$core" || "$core" != "$app" || "$core" != "$dep" || "$core" != "$lock_core" || "$core" != "$lock_app_core" || "$core" != "$lock_app" ]]; then
  echo "Versions divergentes : cœur=$core app=$app dép=$dep lock=$lock_core lock-app-cœur=$lock_app_core lock-app=$lock_app" >&2
  exit 1
fi
if [[ -f fuzz/Cargo.lock ]]; then
  lock_fuzz="$(grep -A2 '^name = "quark-core"$' fuzz/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p' | head -1)"
  if [[ -n "$lock_fuzz" && "$lock_fuzz" != "$core" ]]; then
    echo "Version divergente dans fuzz/Cargo.lock : $lock_fuzz (attendu $core)" >&2
    exit 1
  fi
fi
for file in README.md quark/README.md site/index.html; do
  [[ -f "$file" ]] || continue
  stale="$(grep -oE 'quark-[0-9]+\.[0-9]+\.[0-9]+-linux' "$file" | sed 's/^quark-//; s/-linux$//' | grep -vx "$core" || true)"
  if [[ -n "$stale" ]]; then
    echo "Version périmée dans $file : $(echo "$stale" | tr '\n' ' ')" >&2
    exit 1
  fi
done

if [[ -f CHANGELOG.md ]]; then
  first="$(sed -n 's/^## \[\([^]]*\)\].*/\1/p' CHANGELOG.md | head -1)"
  if [[ "$first" != "$core" ]]; then
    echo "CHANGELOG.md : première section $first (attendu $core)" >&2
    exit 1
  fi
fi
for file in README.md quark/README.md; do
  [[ -f "$file" ]] || continue
  if ! grep -qF "**Version $core**" "$file" || ! grep -qF "Quark $core" "$file"; then
    echo "$file : mention **Version $core** ou Quark $core absente" >&2
    exit 1
  fi
done
if [[ -f docs/release-notes.md ]]; then
  notes="$(sed -n 's/^# Quark \([^ ]*\).*/\1/p' docs/release-notes.md | head -1)"
  if [[ "$notes" != "$core" ]]; then
    echo "docs/release-notes.md : titre pour $notes (attendu $core)" >&2
    exit 1
  fi
fi

# --- Site, wiki et « quoi de neuf » ---------------------------------------
if [[ -f site/index.html ]]; then
  for needle in "\"softwareVersion\":\"$core\"" ">v$core<" "ver=\"$core\""; do
    if ! grep -qF "$needle" site/index.html; then
      echo "site/index.html : $needle absent" >&2
      exit 1
    fi
  done
  if [[ "$(grep -cE "bn:\"$core[ :]" site/index.html)" -lt 2 ]]; then
    echo "site/index.html : résumé bn (fr/en) non mis à jour pour $core" >&2
    exit 1
  fi
fi
if [[ -f wiki/Home.md ]]; then
  if ! grep -qF "## What's new in $core" wiki/Home.md; then
    echo "wiki/Home.md : section « What's new in $core » absente" >&2
    exit 1
  fi
fi
if [[ -d quark/assets/locales ]]; then
  locales_ok=1
  for file in quark/assets/locales/{fr,en,es,de,pt,ru}.json; do
    [[ -f "$file" ]] || continue
    if ! grep -q "\"whatsnew.body\": \".*Quark $core" "$file"; then
      echo "$file : whatsnew.body ne cite pas Quark $core" >&2
      locales_ok=0
    fi
  done
  [[ "$locales_ok" -eq 1 ]] || exit 1
fi

# --- Paquet AUR : version, source= et sommes -------------------------------
if [[ -f packaging/aur/quark-bin/PKGBUILD || -f packaging/aur/quark-bin/.SRCINFO ]]; then
  aur="packaging/aur/quark-bin"
  for file in "$aur/PKGBUILD" "$aur/.SRCINFO"; do
    [[ -f "$file" ]] || {
      echo "Fichier AUR manquant : $file" >&2
      exit 1
    }
  done
  pkg_pkgver="$(sed -n 's/^pkgver=\([^[:space:]]*\).*$/\1/p' "$aur/PKGBUILD" | head -1)"
  pkg_pkgrel="$(sed -n 's/^pkgrel=\([^[:space:]]*\).*$/\1/p' "$aur/PKGBUILD" | head -1)"
  src_pkgver="$(sed -n 's/^[[:space:]]*pkgver[[:space:]]*=[[:space:]]*\([^[:space:]]*\).*$/\1/p' "$aur/.SRCINFO" | head -1)"
  src_pkgrel="$(sed -n 's/^[[:space:]]*pkgrel[[:space:]]*=[[:space:]]*\([^[:space:]]*\).*$/\1/p' "$aur/.SRCINFO" | head -1)"
  if [[ "$pkg_pkgver" != "$core" || "$src_pkgver" != "$core" ]]; then
    echo "Version AUR périmée : PKGBUILD=$pkg_pkgver .SRCINFO=$src_pkgver (attendu $core)" >&2
    exit 1
  fi
  if [[ -z "$pkg_pkgrel" || "$pkg_pkgrel" != "$src_pkgrel" ]]; then
    echo "pkgrel AUR divergent : PKGBUILD=$pkg_pkgrel .SRCINFO=$src_pkgrel" >&2
    exit 1
  fi

  # URL `source=` du PKGBUILD, avec ${pkgver} résolu vers la version courante.
  source_block="$(sed -n '/^source=(/,/^)/p' "$aur/PKGBUILD")"
  resolved_sources="$(printf '%s\n' "$source_block" | CORE="$core" perl -pe 's/\$\{url\}/https:\/\/github.com\/Matheotaku4\/Quark/g; s/\$\{pkgver\}/$ENV{CORE}/g')"
  archive_url="https://github.com/Matheotaku4/Quark/releases/download/v$core/quark-$core-linux-x86_64.tar.gz"
  license_url="https://raw.githubusercontent.com/Matheotaku4/Quark/v$core/LICENSE"
  if ! printf '%s\n' "$resolved_sources" | grep -qF "$archive_url"; then
    echo "PKGBUILD : source= de l'archive absente ou périmée (attendu $archive_url)" >&2
    exit 1
  fi
  if ! printf '%s\n' "$resolved_sources" | grep -qF "$license_url"; then
    echo "PKGBUILD : source= de la licence absente ou périmée (attendu $license_url)" >&2
    exit 1
  fi
  # `.SRCINFO` doit lister les mêmes URL, déjà résolues et à la bonne version.
  srcinfo_sources="$(sed -n 's/^[[:space:]]*source = //p' "$aur/.SRCINFO")"
  if ! printf '%s\n' "$srcinfo_sources" | grep -qxF "quark-$core-linux-x86_64.tar.gz::$archive_url"; then
    echo ".SRCINFO : source= de l'archive absente ou périmée (attendu quark-$core-linux-x86_64.tar.gz::$archive_url)" >&2
    exit 1
  fi
  if ! printf '%s\n' "$srcinfo_sources" | grep -qxF "LICENSE::$license_url"; then
    echo ".SRCINFO : source= de la licence absente ou périmée (attendu LICENSE::$license_url)" >&2
    exit 1
  fi
  if [[ "$(printf '%s\n' "$srcinfo_sources" | grep -c '\.tar\.gz' || true)" -ne 1 ]]; then
    echo ".SRCINFO : une seule source d'archive attendue" >&2
    exit 1
  fi

  # Sommes : mêmes valeurs dans PKGBUILD et .SRCINFO ; 64 hexadécimaux ou
  # `SKIP` explicite pour l'archive uniquement (inconnue avant la construction
  # de la release).
  mapfile -t pkg_sums < <(sed -n '/^sha256sums=(/,/^)/p' "$aur/PKGBUILD" | sed -n "s/^[[:space:]]*'\([^']*\)'.*$/\1/p")
  mapfile -t src_sums < <(sed -n 's/^[[:space:]]*sha256sums = //p' "$aur/.SRCINFO")
  if [[ "${#pkg_sums[@]}" -ne 2 || "${#src_sums[@]}" -ne 2 ]]; then
    echo "Sommes AUR : deux sommes attendues dans PKGBUILD et .SRCINFO (trouvé ${#pkg_sums[@]} et ${#src_sums[@]})" >&2
    exit 1
  fi
  for i in 0 1; do
    if [[ "${pkg_sums[$i]}" != "${src_sums[$i]}" ]]; then
      echo "Sommes AUR divergentes entre PKGBUILD et .SRCINFO (entrée $((i + 1)) : ${pkg_sums[$i]} / ${src_sums[$i]})" >&2
      exit 1
    fi
    if [[ "${pkg_sums[$i]}" != "SKIP" && ! "${pkg_sums[$i]}" =~ ^[0-9a-f]{64}$ ]]; then
      echo "Somme AUR invalide (entrée $((i + 1)) : ${pkg_sums[$i]}) : 64 hexadécimaux ou SKIP attendus" >&2
      exit 1
    fi
  done
  # La somme de LICENSE est toujours vérifiable localement : jamais SKIP.
  if [[ "${pkg_sums[1]}" == "SKIP" ]]; then
    echo "Somme AUR de LICENSE manquante (SKIP) : écrire le sha256 de LICENSE." >&2
    exit 1
  fi
  license_sha="$(sha256sum LICENSE | cut -d' ' -f1)"
  if [[ "${pkg_sums[1]}" != "$license_sha" ]]; then
    echo "Somme AUR de LICENSE périmée : ${pkg_sums[1]} (sha256 de LICENSE : $license_sha)" >&2
    exit 1
  fi
  # Celle de l'archive n'est connue qu'après la construction de la release.
  # Sur le commit exact du tag, `SKIP` reste toléré (limite documentée : la
  # somme n'existe pas encore) ; dès que `main` avance après le tag, le
  # contrôle l'impose : lancer tools/update-aur-checksums.sh <version>.
  if [[ "${pkg_sums[0]}" == "SKIP" ]]; then
    tag_ref="v$core"
    head_tag="$(git describe --exact-match --tags HEAD 2>/dev/null || true)"
    if [[ "$head_tag" == "$tag_ref" ]]; then
      echo "note: somme AUR de l'archive $core en attente (SKIP) sur le tag : lancer tools/update-aur-checksums.sh $core puis committer sur main après publication." >&2
    elif git rev-parse --verify -q "refs/tags/$tag_ref" >/dev/null; then
      echo "Somme AUR de l'archive $core encore SKIP alors que le tag $tag_ref existe : lancer tools/update-aur-checksums.sh $core et committer depuis main." >&2
      exit 1
    else
      echo "note: sommes AUR $core en attente (SKIP) avant publication : lancer tools/update-aur-checksums.sh $core après publication." >&2
    fi
  fi
fi

if [[ -f flatpak/io.github.matheotaku4.quark.metainfo.xml ]]; then
  appstream="$(grep -oE '<release version="[^"]+"' flatpak/io.github.matheotaku4.quark.metainfo.xml | head -1 | sed 's/.*"\(.*\)"/\1/')"
  if [[ "$appstream" != "$core" ]]; then
    echo "Version du metainfo Flatpak périmée : $appstream (attendu $core)" >&2
    exit 1
  fi
fi
if [[ -f quark/Cargo.lock ]] && ! grep -q 'name = "quark-native"' quark/Cargo.lock && ! grep -q 'name = "quark-native"' quark/Cargo.toml; then
  :
else
  echo "Le nom quark-native traîne encore dans quark/Cargo.toml ou quark/Cargo.lock" >&2
  exit 1
fi
echo "Version alignée : $core"
