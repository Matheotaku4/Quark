#!/usr/bin/env bash
# Change la version dans les manifestes, les lockfiles et la documentation.
# Ajoute aussi l'entrée de release du metainfo Flatpak (sans toucher à
# l'historique) et met à jour le paquet AUR : `.SRCINFO` et URL `source=`
# suivent la nouvelle version ; les sommes SHA-256 sont invalidées par `SKIP`
# tant que les assets de la release ne sont pas publiés. Lancer ensuite
# `tools/update-aur-checksums.sh <version>` après publication.
set -euo pipefail
version="${1:?usage: tools/bump-version.sh <version>}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?$ ]] || {
  echo "version invalide : $version" >&2
  exit 2
}
cd "$(dirname "$0")/.."
old="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
[[ -n "$old" ]] || {
  echo "version actuelle introuvable dans Cargo.toml" >&2
  exit 1
}
# Manifestes : cœur (quark-core) et application (quark, dépendance comprise).
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' Cargo.toml
perl -0pi -e 's/^version = ".*"$/version = "'"$version"'"/m' quark/Cargo.toml
perl -0pi -e 's/(quark = \{ package = "quark-core", path = "\.\.", version = ")[^"]+"/${1}'"$version"'"/' quark/Cargo.toml
# Lockfiles : le cœur et l'application portent le même numéro.
perl -0pi -e 's/(\[\[package\]\]\nname = "quark-core"\nversion = ")[^"]+"/${1}'"$version"'"/g' Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark-core"\nversion = ")[^"]+"/${1}'"$version"'"/g' quark/Cargo.lock
perl -0pi -e 's/(\[\[package\]\]\nname = "quark"\nversion = ")[^"]+"/${1}'"$version"'"/g' quark/Cargo.lock
if [[ -f fuzz/Cargo.lock ]]; then
  perl -0pi -e 's/(\[\[package\]\]\nname = "quark-core"\nversion = ")[^"]+"/${1}'"$version"'"/g' fuzz/Cargo.lock
fi
# Documentation, site et recettes de paquets.
OLD="$old" NEW="$version" perl -0pi -e 's/\*\*Version \Q$ENV{OLD}\E\*\*/**Version $ENV{NEW}**/g; s/quark-\Q$ENV{OLD}\E-linux-x86_64/quark-$ENV{NEW}-linux-x86_64/g; s/Quark \Q$ENV{OLD}\E/Quark $ENV{NEW}/g' README.md quark/README.md 2>/dev/null || true
if [[ -f site/index.html ]]; then
  # La version du JSON-LD, le badge de téléchargement et la constante JS ;
  # le résumé `bn` est rédigé à la main et n'est pas réécrit.
  OLD="$old" NEW="$version" perl -0pi -e 's/"softwareVersion":"\Q$ENV{OLD}\E"/"softwareVersion":"$ENV{NEW}"/g; s/>v\Q$ENV{OLD}\E</>v$ENV{NEW}</g; s/ver="\Q$ENV{OLD}\E"/ver="$ENV{NEW}"/g' site/index.html
fi
if [[ -f packaging/aur/quark-bin/PKGBUILD ]]; then
  aur="packaging/aur/quark-bin"
  perl -0pi -e 's/^pkgver=.*$/pkgver='"$version"'/m; s/^pkgrel=.*$/pkgrel=1/m' "$aur/PKGBUILD"
  # `.SRCINFO` : version, `source=` et sommes suivent la nouvelle version.
  perl -0pi -e 's/^(\s*)pkgver = .*$/${1}pkgver = '"$version"'/m; s/^(\s*)pkgrel = .*$/${1}pkgrel = 1/m' "$aur/.SRCINFO"
  perl -pi -e 's/quark-[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?-linux-x86_64\.tar\.gz/quark-'"$version"'-linux-x86_64.tar.gz/g; s/\/v[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?\//\/v'"$version"'\//g' "$aur/.SRCINFO"
  # La somme de LICENSE est toujours connaissable : elle est écrite tout de
  # suite. Celle de l'archive reste `SKIP` jusqu'à la publication ; le
  # contrôle refuse ce `SKIP` sur `main` dès que le tag existe.
  lic_sha="$(sha256sum LICENSE | cut -d' ' -f1)"
  LIC_SHA="$lic_sha" perl -0pi -e 's/sha256sums=\(\n(?:  \x27[^\x27]*\x27\n)+\)/sha256sums=(\n  \x27SKIP\x27\n  \x27$ENV{LIC_SHA}\x27\n)/' "$aur/PKGBUILD"
  LIC_SHA="$lic_sha" perl -0pi -e 's/^(\s*sha256sums = ).*$/$1 . ($i++ ? $ENV{LIC_SHA} : "SKIP")/mge' "$aur/.SRCINFO"
  OLD="$old" NEW="$version" perl -0pi -e 's/Initial upload: \Q$ENV{OLD}\E-1/Initial upload: $ENV{NEW}-1/g' "$aur/README.md" 2>/dev/null || true
  echo "AUR : somme LICENSE renseignée, somme de l'archive SKIP ; lancer tools/update-aur-checksums.sh $version après publication."
fi
if [[ -f flatpak/io.github.matheotaku4.quark.metainfo.xml ]]; then
  # Nouvelle entrée <release> en tête, datée du jour, sans écraser l'historique.
  today="$(date -u +%F)"
  python3 - "$version" "$today" <<'PY'
import re
import sys

version, today = sys.argv[1], sys.argv[2]
path = "flatpak/io.github.matheotaku4.quark.metainfo.xml"
text = open(path, encoding="utf-8").read()
if re.search(rf'<release version="{re.escape(version)}"', text):
    print(f"metainfo : entrée {version} déjà présente, historique inchangé")
else:
    entry = (
        f'    <release version="{version}" date="{today}">\n'
        f'      <url type="details">https://github.com/Matheotaku4/Quark/releases/tag/v{version}</url>\n'
        '      <description>\n'
        f'        <p>Quark {version} release notes.</p>\n'
        '      </description>\n'
        '    </release>\n'
    )
    updated, count = re.subn(r"(<releases>\n)", lambda match: match.group(1) + entry, text, count=1)
    if count != 1:
        raise SystemExit("metainfo : balise <releases> introuvable")
    open(path, "w", encoding="utf-8").write(updated)
    print(f"metainfo : entrée {version} ajoutée ({today})")
PY
fi
echo "Quark $version"
