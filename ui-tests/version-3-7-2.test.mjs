import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const count = (source, needle) => source.split(needle).length - 1;

test("l'overlay FPS est actif par défaut, de la taille de Steam, basculé par F8 et personnalisable", () => {
  const settings = read("src/config/settings.rs");
  const fps = read("src/fps.rs");
  assert.match(settings, /pub struct FpsOverlayOptions/);
  assert.match(settings, /pub fps_overlay: FpsOverlayOptions/);
  assert.match(settings, /enabled: true/);
  assert.match(settings, /toggle_key: "F8"\.to_string\(\)/);
  assert.match(settings, /font_size: 16/);
  for (const position of ["top-left", "top-center", "top-right", "middle-left", "middle-right", "bottom-left", "bottom-center", "bottom-right"]) {
    assert.ok(settings.includes(`"${position}"`), `position absente : ${position}`);
  }
  assert.doesNotMatch(settings, /fps_only,position=/);
  assert.match(settings, /fps,legacy_layout=0,frametime=0,hud_compact=1,table_columns=\{table_columns\},width=\{width\}/);
  assert.match(settings, /table_columns=\{table_columns\}/);
  assert.match(settings, /fps_text=\\u\{a0\}/);
  assert.match(settings, /hide_fps_superscript=1/);
  assert.match(settings, /background_alpha=0\.00/);
  assert.match(settings, /offset_x=\{offset_x\}/);
  assert.match(fps, /toggle_hud=/);
  assert.match(fps, /autostart_log=1/);
  assert.match(fps, /log_interval=\{LOG_INTERVAL_MS\}/);
});

test("l'overlay et la moyenne des FPS sont branchés au lancement et à la fin de session", () => {
  const lib = read("src/lib.rs");
  const proton = read("src/proton.rs");
  const launch = read("quark-tauri/src/launch.rs");
  const main = read("quark-tauri/src/main.rs");
  assert.match(lib, /pub mod fps;/);
  assert.match(proton, /settings\.fps_overlay\.enabled/);
  assert.match(proton, /"Overlay FPS"/);
  assert.match(proton, /append_logging/);
  assert.match(proton, /"MANGOHUD" \| "MANGOHUD_CONFIG"/);
  assert.match(launch, /prepare_log_dir/);
  assert.match(launch, /finish_session/);
  assert.match(launch, /record_session_with_fps/);
  assert.match(main, /fps_avg: Option<f64>/);
  assert.match(main, /fps_avg: game\.average_fps\(\)/);
});

test("l'Aperçu affiche une entrée FPS moyens calculée sur les sessions", () => {
  const game = read("src/config/game.rs");
  const types = read("src/config/types.rs");
  const library = read("quark-tauri/ui/library.js");
  assert.match(types, /pub fps_avg: Option<f32>/);
  assert.match(game, /pub fn average_fps\(&self\) -> Option<f64>/);
  assert.match(game, /pub fn record_session_with_fps/);
  assert.match(library, /row2\(t\("overview\.fpsAvg"\), g\.fpsAvg/);
});

test("le bouton + est centré et les sélecteurs Trier par et Regrouper par ont la même taille", () => {
  const html = read("quark-tauri/ui/index.html");
  const css = read("quark-tauri/ui/styles.css");
  const library = read("quark-tauri/ui/library.js");
  const sort = html.indexOf('id="sort"'), add = html.indexOf('id="add-game"'), group = html.indexOf('id="group"');
  assert.ok(sort > 0 && add > sort && group > add, "ordre tri, +, regroupement attendu");
  assert.match(html, /<footer class="side-foot"><div class="qpick"><button class="qpick-btn" id="sort"/);
  assert.match(html, /id="sort-menu" role="listbox"/);
  assert.match(html, /id="group-menu" role="listbox"/);
  assert.match(css, /\.side-foot\{display:grid;grid-template-columns:minmax\(0,1fr\) 30px minmax\(0,1fr\)/);
  assert.match(css, /\.side-foot \.tb\{[^}]*justify-self:center/);
  assert.match(css, /\.qpick-btn\{[^}]*width:100%/);
  assert.match(css, /\.qpick\{position:relative;min-width:0\}/);
  assert.match(css, /\.qpick-menu\{[^}]*bottom:calc\(100% \+ 6px\)/);
  assert.match(css, /body\.deck \.side-foot\{grid-template-columns:minmax\(0,1fr\) 36px minmax\(0,1fr\)/);
  assert.match(library, /library_sort: \(\) => \["recent", "name", "playtime", "added", "favorites"\]/);
  assert.match(library, /group_by: \(\) => \["status", "store", "genre", "year", "none"\]/);
  assert.match(library, /function renderPicks\(\)/);
  assert.match(library, /qpick-opt/);
});

test("les listes Trier par et Regrouper par se choisissent en maintenant le clic puis en relâchant", () => {
  const core = read("quark-tauri/ui/core.js");
  const app = read("quark-tauri/ui/app.js");
  assert.match(core, /addEventListener\("pointerdown"/);
  assert.match(core, /addEventListener\("pointermove"/);
  assert.match(core, /addEventListener\("pointerup"/);
  assert.match(core, /elementFromPoint/);
  assert.match(core, /async function commitPick/);
  assert.match(core, /option\.dataset\.pickValue/);
  assert.match(core, /event\.key === "ArrowDown"/);
  assert.match(core, /event\.key === "Enter"/);
  assert.match(core, /event\.key === "Escape"/);
  assert.match(core, /\["#sort", t\("sort\.by"\)\]/);
  assert.match(core, /\["#group", t\("group\.by"\)\]/);
  assert.doesNotMatch(app, /id === "sort"/);
  assert.doesNotMatch(app, /id === "group"/);
  assert.match(app, /id\.startsWith\("f-"\)/);
});

test("les réglages proposent une carte Overlay FPS complète", () => {
  const settings = read("quark-tauri/ui/settings.js");
  assert.match(settings, /L\("Overlay FPS", "FPS overlay"\)/);
  assert.match(settings, /swk\("fps_overlay\.enabled"/);
  assert.match(settings, /textk\("fps_overlay\.toggle_key"/);
  assert.match(settings, /selk\("fps_overlay\.position"/);
  assert.match(settings, /rangek\("fps_overlay\.font_size", [^\n]*8, 72, 1/);
  assert.match(settings, /textk\("fps_overlay\.color"/);
  assert.doesNotMatch(settings, /fps_overlay\.background_alpha/);
  assert.match(settings, /\["middle-left", L\("Milieu gauche", "Middle left"\)\]/);
  assert.match(settings, /\["middle-right", L\("Milieu droite", "Middle right"\)\]/);
  assert.match(settings, /overlay fps compteur counter/);
});

test("les nouveaux libellés et la note de version sont traduits dans les six langues", () => {
  const i18n = read("quark-tauri/ui/i18n.js");
  const ru = read("quark-tauri/ui/i18n-ru.js");
  const extra = read("quark-tauri/ui/i18n-extra.js");
  for (const key of ["overview.fpsAvg", "sort.by", "group.by"]) {
    assert.equal(count(i18n, `"${key}":`), 5, key);
    assert.equal(count(ru, `"${key}":`), 1, key);
  }
  const version = read("Cargo.toml").match(/^version = "([^"]+)"/m)[1];
  assert.equal(count(extra, `"whatsnew.body": "Quark ${version}`), 5);
  assert.equal(count(ru, `"whatsnew.body": "Quark ${version}`), 1);
});
