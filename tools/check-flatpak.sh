#!/usr/bin/env bash
# Vérifications locales de la recette Flathub et de la fiche du magasin.
# N'utilise que Python stdlib ; lance aussi les validateurs présents dans le
# PATH (desktop-file-validate, appstreamcli, flatpak-builder-lint).
set -euo pipefail
cd "$(dirname "$0")/.."

python3 - <<'PY'
import json
import os
import re
import struct
import subprocess
import sys
try:
    import tomllib  # Python 3.11+
except ModuleNotFoundError:  # Python 3.10 (ubuntu-22.04)
    tomllib = None
import xml.etree.ElementTree as ET
from datetime import date
from pathlib import Path

errors = []
notes = []

def fail(message):
    errors.append(message)

ID = "io.github.matheotaku4.quark"
manifest_path = Path("flatpak") / f"{ID}.yml"
bundle_path = Path("flatpak") / f"{ID}.bundle.yml"
metainfo_path = Path("flatpak") / f"{ID}.metainfo.xml"
desktop_path = Path("flatpak") / f"{ID}.desktop"
sources_path = Path("flatpak/cargo-sources.json")
flathub_json_path = Path("flatpak/flathub.json")
icon_path = Path("assets/quark.png")
lock_path = Path("quark/Cargo.lock")

for path in (manifest_path, bundle_path, metainfo_path, desktop_path, sources_path, flathub_json_path, icon_path, lock_path):
    if not path.is_file():
        fail(f"fichier manquant : {path}")
if errors:
    for message in errors:
        print(f"ERREUR: {message}", file=sys.stderr)
    sys.exit(1)

def load_cargo_lock(path):
    text = path.read_text()
    if tomllib is not None:
        return tomllib.loads(text)
    # Repli pour Python 3.10 : seuls name, version, source et checksum des
    # blocs [[package]] sont nécessaires aux contrôles.
    packages = []
    block = {}
    for raw in text.splitlines():
        line = raw.strip()
        if line == "[[package]]":
            if block:
                packages.append(block)
            block = {}
        elif "=" in line and not line.startswith("["):
            key, value = line.split("=", 1)
            key = key.strip()
            value = value.strip()
            if key in ("name", "version", "source", "checksum") and value.startswith('"') and value.endswith('"'):
                block[key] = value[1:-1]
    if block:
        packages.append(block)
    return {"package": packages}

manifest_text = manifest_path.read_text()
bundle_text = bundle_path.read_text()
version = re.search(r'^version = "([^"]+)"', Path("Cargo.toml").read_text(), re.M).group(1)
quark_lock = load_cargo_lock(lock_path)

# --- Manifeste source ------------------------------------------------------
for pattern, label in [
    (rf"^app-id: {re.escape(ID)}$", "app-id"),
    (r"^runtime: org\.gnome\.Platform$", "runtime GNOME"),
    (r'^runtime-version: "[0-9]+"$', "runtime-version numérique"),
    (r"^sdk: org\.gnome\.Sdk$", "SDK GNOME"),
    (r"^\s*- org\.freedesktop\.Sdk\.Extension\.rust-stable$", "extension rust-stable"),
    (r"^command: quark$", "commande quark"),
    (r"^\s*- --filesystem=host$", "accès aux jeux de l'hôte"),
    (r"^build-options:$", "build-options"),
    (r"^\s*append-path: /usr/lib/sdk/rust-stable/bin$", "PATH Rust"),
    (r"^\s*CARGO_HOME: /run/build/quark/cargo$", "CARGO_HOME"),
    (r'^\s*CARGO_NET_OFFLINE: "true"$', "CARGO_NET_OFFLINE"),
    (r"^\s*commit: [0-9a-f]{40}$", "commit source épinglé"),
    (r"^\s*url: https://github\.com/Matheotaku4/Quark\.git$", "URL source"),
    (r"^\s*- cargo-sources\.json$", "source cargo-sources.json"),
    (r"cargo build --release --locked --offline --manifest-path quark/Cargo\.toml", "build hors ligne"),
    (r"/bin/quark", "installation du binaire"),
    (r"/share/applications/io\.github\.matheotaku4\.quark\.desktop", "installation du desktop"),
    (r"/share/icons/hicolor/512x512/apps/io\.github\.matheotaku4\.quark\.png", "installation de l'icône"),
    (r"/share/metainfo/io\.github\.matheotaku4\.quark\.metainfo\.xml", "installation du metainfo"),
    (r"/share/licenses/io\.github\.matheotaku4\.quark/LICENSE", "installation de la licence"),
]:
    if not re.search(pattern, manifest_text, re.M):
        fail(f"manifeste : {label} introuvable ou incorrect ({pattern})")
# Le bundle GitHub et la recette source doivent utiliser le même runtime.
for key, label in (("runtime", "runtime"), ("runtime-version", "runtime-version"), ("sdk", "sdk")):
    source_match = re.search(rf'^{key}: "?([^"\n]+)"?$', manifest_text, re.M)
    bundle_match = re.search(rf'^{key}: "?([^"\n]+)"?$', bundle_text, re.M)
    if not source_match or not bundle_match:
        fail(f"bundle : {label} introuvable")
    elif source_match.group(1).strip() != bundle_match.group(1).strip():
        fail(
            f"bundle : {label} différent de la recette source "
            f"({bundle_match.group(1).strip()} au lieu de {source_match.group(1).strip()})"
        )
if "appstream-compose: false" in manifest_text:
    fail("manifeste : appstream-compose désactivé")
if re.search(r"^\s*type: dir$", manifest_text, re.M) or re.search(r"^\s*path: quark$", manifest_text, re.M):
    fail("manifeste : source locale ou binaire précompilé interdit")
if re.search(r"^\s*-\s+--socket=x11$", manifest_text, re.M):
    fail("manifeste : --socket=x11 avec fallback-x11")

try:
    import yaml  # type: ignore
except ImportError:
    yaml = None
if yaml is not None:
    data = yaml.safe_load(manifest_text)
    if data.get("app-id") != ID or data.get("id") not in (None, ID):
        fail("YAML : app-id incohérent")
    modules = data.get("modules") or []
    if len(modules) != 1 or modules[0].get("name") != "quark":
        fail("YAML : un seul module quark attendu")
    else:
        sources = modules[0].get("sources") or []
        git_sources = [s for s in sources if isinstance(s, dict) and s.get("type") == "git"]
        if len(git_sources) != 1:
            fail(f"YAML : un seul source git attendu, trouvé {len(git_sources)}")
        else:
            git = git_sources[0]
            if git.get("url") != "https://github.com/Matheotaku4/Quark.git":
                fail("YAML : URL git incorrecte")
            if not re.fullmatch(r"[0-9a-f]{40}", str(git.get("commit", ""))):
                fail("YAML : commit git manquant ou invalide")
            if "tag" in git and "branch" in git:
                fail("YAML : tag et branch ensemble")
            if "branch" in git:
                fail("YAML : une branche n'est pas reproductible")
        others = [s for s in sources if not isinstance(s, dict) or s.get("type") != "git"]
        for source in others:
            if isinstance(source, str) and source != "cargo-sources.json":
                fail(f"YAML : source inattendue {source}")
            if isinstance(source, dict) and source.get("type") == "dir":
                fail("YAML : source dir interdite")
else:
    notes.append("PyYAML absent : analyse YAML complète sautée")

commit_match = re.search(r"^\s*commit: ([0-9a-f]{40})$", manifest_text, re.M)
source_commit = commit_match.group(1) if commit_match else None

def git(*args, check=False):
    return subprocess.run(["git", *args], capture_output=True, check=check)

MANIFEST_PATH = "flatpak/io.github.matheotaku4.quark.yml"
# Équivalence complète : le commit épinglé doit porter exactement le même arbre
# de build que la copie locale et que le tag. Seuls les fichiers qui ne servent
# pas à la construction Flatpak (manifeste lui-même, documentation, site, wiki,
# paquets, CI et fuzz) sont exclus de la comparaison.
BUILD_EXCLUDES = (
    MANIFEST_PATH,
    "CHANGELOG.md",
    "README.md",
    "quark/README.md",
    "packaging/",
    "docs/",
    "site/",
    "wiki/",
    ".github/",
    "fuzz/",
)

def is_build_path(path):
    return not any(path == item or (item.endswith("/") and path.startswith(item)) for item in BUILD_EXCLUDES)

def tracked_build_paths(ref):
    listing = git("ls-tree", "-r", "--name-only", ref)
    if listing.returncode != 0:
        return None
    return sorted(p for p in listing.stdout.decode("utf-8", "replace").splitlines() if p and is_build_path(p))

# Contexte de release : le tag exact est construit, ou la release est
# déclenchée à la main. Hors release (push de branche, pull request), le CI
# Flatpak construit le code courant via ci-current.yml : un écart entre le
# commit épinglé et l'arbre local est alors signalé en note, pas en erreur.
release_context = (
    "--release" in sys.argv
    or os.environ.get("GITHUB_REF_TYPE") == "tag"
    or os.environ.get("GITHUB_EVENT_NAME") == "workflow_dispatch"
    or git("describe", "--exact-match", "--tags", "HEAD").returncode == 0
)

if source_commit:
    has_commit = git("cat-file", "-e", f"{source_commit}^{{commit}}").returncode == 0
    if not has_commit:
        notes.append(f"commit source {source_commit[:10]} absent du clone local (clone superficiel ?)")
    else:
        pinned_paths = tracked_build_paths(source_commit)
        if pinned_paths is None:
            fail("commit source : arbre illisible")
            pinned_paths = []
        for required in ("Cargo.toml", "Cargo.lock", "LICENSE", "quark/Cargo.toml", "quark/Cargo.lock", "quark/src/main.rs"):
            if required not in pinned_paths:
                fail(f"commit source : {required} absent de l'arbre de build")
        local_diffs = []
        for path in pinned_paths:
            if not Path(path).is_file():
                local_diffs.append(f"{path} absent de la copie locale")
                continue
            blob = git("show", f"{source_commit}:{path}")
            if blob.returncode != 0:
                continue
            if blob.stdout != Path(path).read_bytes():
                local_diffs.append(f"{path} diffère de la copie locale")
        local_paths = tracked_build_paths("HEAD") or []
        for path in local_paths:
            if path not in pinned_paths:
                local_diffs.append(f"{path} présent localement mais absent du commit épinglé")
        if local_diffs:
            if release_context:
                for diff in local_diffs:
                    fail(f"commit source : {diff}")
            else:
                notes.append(
                    f"commit source {source_commit[:10]} différent de l'arbre local ({len(local_diffs)} fichier(s) de build) : "
                    "hors release, le CI Flatpak construit le code courant via ci-current.yml"
                )
        # Une fois le tag publié, le commit épinglé doit appartenir à son
        # historique et tout l'arbre de build doit être identique au tag.
        tag_ref = f"v{version}"
        tag = git("rev-parse", "--verify", f"{tag_ref}^{{commit}}")
        if tag.returncode == 0:
            tag_commit = tag.stdout.decode().strip()
            if git("merge-base", "--is-ancestor", source_commit, tag_commit).returncode != 0:
                fail(f"tag {tag_ref} : le commit épinglé {source_commit[:10]} n'est pas dans son historique")
            changed = git("diff", "--name-only", source_commit, tag_commit)
            if changed.returncode != 0:
                fail(f"tag {tag_ref} : comparaison impossible avec le commit épinglé")
            else:
                for path in changed.stdout.decode("utf-8", "replace").splitlines():
                    if path and is_build_path(path):
                        fail(f"tag {tag_ref} : {path} diffère entre le commit épinglé et le tag")
        else:
            notes.append(f"tag {tag_ref} absent du clone local : épinglage non comparé au tag")

# --- Sources Cargo hors ligne ---------------------------------------------
sources = json.loads(sources_path.read_text())
if not isinstance(sources, list):
    fail("cargo-sources.json : liste attendue")
    sources = []
for entry in sources:
    if not isinstance(entry, dict) or entry.get("type") not in ("archive", "inline", "shell"):
        fail(f"cargo-sources.json : entrée non autorisée {entry!r}")
    if entry.get("type") == "inline" and not entry.get("dest-filename"):
        fail("cargo-sources.json : inline sans dest-filename")
archives = {e.get("url"): e for e in sources if e.get("type") == "archive"}
inlines = {
    (e.get("dest"), e.get("dest-filename")): e
    for e in sources if e.get("type") == "inline"
}

crates = [p for p in quark_lock["package"] if p.get("source") == "registry+https://github.com/rust-lang/crates.io-index"]
expected_urls = set()
for package in crates:
    name, pkg_version, checksum = package["name"], package["version"], package.get("checksum")
    url = f"https://static.crates.io/crates/{name}/{name}-{pkg_version}.crate"
    expected_urls.add(url)
    entry = archives.get(url)
    if entry is None:
        fail(f"cargo-sources.json : crate manquante {name} {pkg_version}")
        continue
    if checksum and entry.get("sha256") != checksum:
        fail(f"cargo-sources.json : sha256 différent pour {name} {pkg_version}")
    dest = f"cargo/vendor/{name}-{pkg_version}"
    checksum_entry = inlines.get((dest, ".cargo-checksum.json"))
    if checksum_entry is None:
        fail(f"cargo-sources.json : .cargo-checksum.json manquant pour {name} {pkg_version}")
    elif checksum and checksum not in checksum_entry.get("contents", ""):
        fail(f"cargo-sources.json : checksum inline différent pour {name} {pkg_version}")

git_packages = [p for p in quark_lock["package"] if str(p.get("source", "")).startswith("git+")]
for package in git_packages:
    source = package["source"]
    commit = source.rsplit("#", 1)[-1]
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        fail(f"verrou Cargo : commit git invalide pour {package['name']}")
        continue
    url_match = re.search(rf"https://codeload\.github\.com/[^/]+/[^/]+/tar\.gz/{commit}", "\n".join(archives))
    if not url_match:
        fail(f"cargo-sources.json : archive git manquante pour {package['name']}")
        continue
    expected_urls.add(url_match.group(0))
    if not any(e.get("type") == "shell" and package["name"] in " ".join(e.get("commands", [])) for e in sources):
        fail(f"cargo-sources.json : copie du paquet git absente pour {package['name']}")
    if not any(dest == f"cargo/vendor/{package['name']}" and name == "Cargo.toml" for dest, name in inlines):
        fail(f"cargo-sources.json : Cargo.toml inline manquant pour {package['name']}")

extra_urls = set(archives) - expected_urls
if extra_urls:
    fail(f"cargo-sources.json : {len(extra_urls)} archive(s) hors verrou (régénérer le fichier)")

config = inlines.get(("cargo", "config"))
if config is None:
    fail("cargo-sources.json : configuration Cargo inline manquante")
else:
    contents = config.get("contents", "")
    for needle in ("[source.vendored-sources]", 'directory = "cargo/vendor"', "[source.crates-io]", "replace-with = \"vendored-sources\""):
        if needle not in contents:
            fail(f"cargo-sources.json : configuration Cargo sans {needle}")
    for package in git_packages:
        repo = re.match(r"git\+(https://[^?#]+)", package["source"]).group(1).rstrip("/")
        if repo.lower() not in contents.lower():
            fail(f"cargo-sources.json : source git absente de la configuration Cargo ({repo})")
        tag = re.search(r"[?&]tag=([^&#]+)", package["source"])
        if tag and f"tag = \"{tag.group(1)}\"" not in contents:
            fail(f"cargo-sources.json : tag git absent de la configuration Cargo ({tag.group(1)})")

# --- Fiche du magasin ------------------------------------------------------
root = ET.parse(metainfo_path).getroot()
if root.tag != "component" or root.get("type") != "desktop-application":
    fail("metainfo : composant desktop-application attendu")

def text(path):
    element = root.find(path)
    return (element.text or "").strip() if element is not None else ""

if text("id") != ID:
    fail("metainfo : id différent de l'app-id")
if text("name") != "Quark":
    fail("metainfo : nom attendu Quark")
if not text("summary"):
    fail("metainfo : résumé manquant")
if text("metadata_license") != "CC0-1.0":
    fail("metainfo : metadata_license attendue CC0-1.0")
if text("project_license") != "MIT":
    fail("metainfo : project_license attendue MIT")
if text("developer/name") != "Matheotaku4" or root.find("developer").get("id") != "io.github.matheotaku4":
    fail("metainfo : développeur invalide")
description = root.find("description")
if description is None or not any(child.tag in ("p", "ul", "ol") and "".join(child.itertext()).strip() for child in description):
    fail("metainfo : description vide")
if text("launchable") != f"{ID}.desktop" or root.find("launchable").get("type") != "desktop-id":
    fail("metainfo : launchable invalide")
for kind in ("homepage", "bugtracker", "vcs-browser"):
    url = root.find(f"url[@type='{kind}']")
    if url is None or not (url.text or "").startswith("https://"):
        fail(f"metainfo : URL {kind} manquante ou non HTTPS")
rating = root.find("content_rating")
if rating is None or rating.get("type") != "oars-1.1":
    fail("metainfo : content_rating oars-1.1 manquant")
controls = {c.text for c in root.findall("supports/control")}
if not {"keyboard", "pointing"}.issubset(controls):
    fail("metainfo : contrôles clavier et pointeur requis")
releases = root.findall("releases/release")
if not releases:
    fail("metainfo : aucune release")
else:
    first = releases[0]
    if first.get("version") != version:
        fail(f"metainfo : release {first.get('version')} différente de Cargo.toml ({version})")
    try:
        release_date = date.fromisoformat(first.get("date", ""))
        if release_date > date.today():
            fail("metainfo : date de release dans le futur")
    except ValueError:
        fail("metainfo : date de release invalide")
    if first.find("description") is None or not "".join(first.find("description").itertext()).strip():
        fail("metainfo : notes de release vides")

shots = root.findall("screenshots/screenshot")
if not shots:
    fail("metainfo : aucune capture")
default_shots = [s for s in shots if s.get("type") == "default"]
if len(default_shots) != 1:
    fail("metainfo : une seule capture type=default attendue")
seen_files = set()
for shot in shots:
    image = shot.find("image")
    caption = shot.find("caption")
    if image is None or not image.text:
        fail("metainfo : capture sans image")
        continue
    if caption is None or not "".join(caption.itertext()).strip():
        fail(f"metainfo : capture sans légende ({image.text})")
    match = re.fullmatch(
        rf"https://raw\.githubusercontent\.com/Matheotaku4/Quark/([^/]+)/(assets/screenshots/en/[a-z0-9-]+\.png)",
        image.text,
    )
    if not match:
        fail(f"metainfo : URL de capture invalide ou sur une branche ({image.text})")
        continue
    ref, rel = match.group(1), match.group(2)
    if not (re.fullmatch(r"[0-9a-f]{40}", ref) or ref.startswith("v")):
        fail(f"metainfo : capture non épinglée sur un commit ou un tag ({image.text})")
    seen_files.add(rel)
    local = Path(rel)
    if not local.is_file():
        fail(f"metainfo : capture locale introuvable {rel}")
    else:
        data = local.read_bytes()
        if data[:8] != b"\x89PNG\r\n\x1a\n":
            fail(f"metainfo : {rel} n'est pas un PNG")
        else:
            width, height = struct.unpack(">II", data[16:24])
            if width < 640 or height < 360:
                fail(f"metainfo : {rel} trop petite ({width}x{height})")
            if width > 1000 or height > 700:
                fail(f"metainfo : {rel} dépasse 1000x700 ({width}x{height})")
    shot_blob = git("show", f"{ref}:{rel}")
    if shot_blob.returncode != 0:
        if re.fullmatch(r"[0-9a-f]{40}", ref) and git("cat-file", "-e", f"{ref}^{{commit}}").returncode == 0:
            fail(f"metainfo : {rel} absent du commit {ref}")
        else:
            notes.append(f"capture {rel} : commit {ref[:10]} absent du clone local")
    elif local.is_file() and shot_blob.stdout != local.read_bytes():
        fail(f"metainfo : {rel} diffère du fichier du commit {ref}")
if len(seen_files) < 3:
    fail("metainfo : au moins trois captures anglaises attendues")

# --- Fichiers compagnons ---------------------------------------------------
desktop = desktop_path.read_text()
desktop_name = f"{ID}.desktop"
if desktop_path.name != desktop_name:
    fail("desktop : nom de fichier différent de l'app-id")
for expected in (
    "Type=Application",
    "Name=Quark",
    "Exec=quark",
    "StartupWMClass=quark",
    f"Icon={ID}",
    "Categories=Game;",
):
    if expected not in desktop.splitlines():
        fail(f"desktop : ligne manquante {expected}")
if "[Desktop Entry]" not in desktop:
    fail("desktop : section Desktop Entry manquante")
# Le lanceur natif et celui du Flatpak partagent les mêmes clés, sauf l'icône
# (préfixée par l'app-id sous Flatpak).
assets_desktop = Path("assets/quark.desktop")
if not assets_desktop.is_file():
    fail("desktop : assets/quark.desktop manquant")
else:
    def desktop_keys(path):
        return {
            line.split("=", 1)[0]: line.split("=", 1)[1]
            for line in path.read_text().splitlines()
            if "=" in line and not line.startswith("#")
        }
    native = desktop_keys(assets_desktop)
    bundle = desktop_keys(desktop_path)
    for key in ("Type", "Name", "GenericName", "Comment", "Keywords", "Exec", "Terminal", "Categories", "StartupWMClass", "StartupNotify"):
        if native.get(key) != bundle.get(key):
            fail(f"desktop : clé {key} différente entre assets/quark.desktop et la recette Flatpak")

flathub_json = json.loads(flathub_json_path.read_text())
if not isinstance(flathub_json, dict) or not flathub_json.get("only-arches"):
    fail("flathub.json : only-arches manquant")
elif flathub_json.get("skip-arches"):
    fail("flathub.json : only-arches et skip-arches ne vont pas ensemble")
elif "x86_64" not in flathub_json["only-arches"]:
    fail("flathub.json : x86_64 attendu")

icon = icon_path.read_bytes()
if icon[:8] != b"\x89PNG\r\n\x1a\n":
    fail("icône : PNG attendu")
else:
    width, height = struct.unpack(">II", icon[16:24])
    if width < 256 or height < 256:
        fail(f"icône : trop petite ({width}x{height})")
if not Path("LICENSE").is_file():
    fail("LICENSE manquant")
wayland_source = Path("quark/src/wayland.rs")
if wayland_source.is_file() and "FLATPAK_ID" not in wayland_source.read_text():
    fail("wayland.rs : app_id Wayland non aligné sur FLATPAK_ID sous Flatpak")
workflow = Path(".github/workflows/release.yml").read_text()
if f"flatpak/{ID}.bundle.yml" not in workflow:
    fail("release.yml : le bundle GitHub doit utiliser le manifeste .bundle.yml")
flatpak_workflow = Path(".github/workflows/flatpak.yml")
if not flatpak_workflow.is_file():
    fail("workflow .github/workflows/flatpak.yml manquant")
else:
    active_lines = []
    for line in flatpak_workflow.read_text().splitlines():
        stripped = line.lstrip()
        if stripped.startswith("#"):
            continue
        active_lines.append(line.split(" #", 1)[0])
    workflow = "\n".join(active_lines)
    for needle in (
        f"flatpak/{ID}.yml",
        "ci-current.yml",
        "org.flatpak.Builder",
        "flatpak-builder-lint",
        "tools/check-flatpak.sh",
        "--install-deps-from=flathub",
        "--mirror-screenshots-url=https://dl.flathub.org/media",
        "--repo=",
    ):
        if needle not in workflow:
            fail(f"flatpak.yml : {needle} manquant")

if notes:
    for note in notes:
        print(f"note: {note}")
if errors:
    for message in errors:
        print(f"ERREUR: {message}", file=sys.stderr)
    print(f"Flatpak : {len(errors)} erreur(s)", file=sys.stderr)
    sys.exit(1)
print("Flatpak : manifeste, sources Cargo, metainfo, desktop et icône cohérents")
PY

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate flatpak/io.github.matheotaku4.quark.desktop
  echo "desktop-file-validate : ok"
else
  echo "note: desktop-file-validate absent"
fi

if command -v appstreamcli >/dev/null 2>&1; then
  appstreamcli validate --no-net --explain --strict flatpak/io.github.matheotaku4.quark.metainfo.xml
  echo "appstreamcli validate : ok"
else
  echo "note: appstreamcli absent"
fi

if command -v flatpak-builder-lint >/dev/null 2>&1; then
  flatpak-builder-lint manifest flatpak/io.github.matheotaku4.quark.yml
  flatpak-builder-lint appstream flatpak/io.github.matheotaku4.quark.metainfo.xml
  echo "flatpak-builder-lint : ok"
else
  echo "note: flatpak-builder-lint absent"
fi
