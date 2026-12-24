import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const count = (source, needle) => source.split(needle).length - 1;

test("la version 3.7.4 est alignée dans les manifestes, la documentation et le site", () => {
  for (const path of ["Cargo.toml", "quark-tauri/Cargo.toml"]) {
    assert.match(read(path), /^version = "3\.7\.4"$/m, path);
  }
  assert.match(read("quark-tauri/tauri.conf.json"), /"version": "3\.7\.4"/);
  assert.match(read("README.md"), /\*\*Version 3\.7\.4\*\*/);
  assert.match(read("README.md"), /What's new in 3\.7\.4/);
  assert.match(read("README.md"), /quark-3\.7\.4-linux-x86_64/);
  assert.match(read("CHANGELOG.md"), /^## \[3\.7\.4\] - 2026-12-24$/m);
  assert.match(read("docs/release-notes.md"), /^# Quark 3\.7\.4/m);
  assert.match(read("wiki/Home.md"), /What's new in 3\.7\.4/);
  assert.match(read("wiki/Home.md"), /Compatible with 3\.7\.4/);
  const site = read("site/index.html");
  assert.match(site, /"softwareVersion":"3\.7\.4"/);
  assert.match(site, /ver="3\.7\.4"/);
  assert.match(site, /3\.7\.4 : overlay FPS sans point rouge et onglet In game/);
  const meta = read("flatpak/io.github.matheotaku4.quark.metainfo.xml");
  assert.match(meta, /<release version="3\.7\.4" date="2026-12-24">/);
  assert.match(meta, /releases\/tag\/v3\.7\.4/);
  assert.match(meta, /<release version="3\.7\.3" date="2026-12-24">/);
  assert.match(read("packaging/aur/quark-bin/PKGBUILD"), /^pkgver=3\.7\.4$/m);
  assert.match(read("packaging/aur/quark-bin/.SRCINFO"), /pkgver = 3\.7\.4/);
  assert.match(read("packaging/aur/quark-bin/.SRCINFO"), /quark-3\.7\.4-linux-x86_64\.tar\.gz/);
  assert.ok(existsSync(new URL("../docs/verification/3.7.4/README.md", import.meta.url)));
});

test("l'overlay FPS place le point rouge hors écran sans champ d'opacité de fond", () => {
  const settings = read("src/config/settings.rs");
  const fps = read("src/fps.rs");
  assert.doesNotMatch(settings, /fps_only,position=/);
  assert.match(settings, /const HUD_WIDTH: u32 = 16384;/);
  const overlayStruct = settings.slice(settings.indexOf("pub struct FpsOverlayOptions"), settings.indexOf("impl Default for FpsOverlayOptions"));
  assert.ok(overlayStruct.length > 0);
  assert.doesNotMatch(overlayStruct, /background_alpha/);
  assert.match(settings, /impl FpsOverlayOptions[\s\S]*background_alpha=0\.00/);
  assert.match(fps, /les_positions_placent_le_compteur_et_le_point_hors_ecran/);
});

test("les notes de version 3.7.4 sont traduites dans les six langues", () => {
  const extra = read("quark-tauri/ui/i18n-extra.js");
  const ru = read("quark-tauri/ui/i18n-ru.js");
  assert.equal(count(extra, '"whatsnew.body": "Quark 3.7.4'), 5);
  assert.equal(count(ru, '"whatsnew.body": "Quark 3.7.4'), 1);
  assert.match(read("wiki/Proton-Wine-and-Launch-Options.md"), /Settings → In game → FPS overlay/);
  assert.match(read("wiki/Settings.md"), /## In game/);
});
