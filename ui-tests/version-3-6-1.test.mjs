import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("les vues enregistrées sont absentes de l'interface, des réglages et des traductions", () => {
  const library = read("quark-tauri/ui/library.js");
  const app = read("quark-tauri/ui/app.js");
  const css = read("quark-tauri/ui/styles.css");
  const config = read("src/config/settings.rs");
  const extra = read("quark-tauri/ui/i18n-extra.js");
  assert.doesNotMatch(library, /savedViews|applyView|view-select|view-name|view-save|view-delete|library_views|app\.viewId/);
  assert.doesNotMatch(app, /viewId/);
  assert.doesNotMatch(css, /viewbox/);
  assert.doesNotMatch(config, /SavedView|library_views/);
  assert.doesNotMatch(extra, /"views\./);
});

test("le bouton + est entre le tri et le regroupement dans la barre du bas", () => {
  const html = read("quark-tauri/ui/index.html");
  const library = read("quark-tauri/ui/library.js");
  const core = read("quark-tauri/ui/core.js");
  const sort = html.indexOf('id="sort"');
  const add = html.indexOf('id="add-game"');
  const group = html.indexOf('id="group"');
  assert.ok(sort > 0 && add > sort && group > add, "ordre tri, +, regroupement attendu");
  assert.match(html, /id="add-game"[^>]*data-act="add"[\s\S]{0,160}<path d="M12 5v14"\/>/);
  assert.match(core, /\["#add-game", t\("x\.add"\)\]/);
  assert.match(core, /selector === "#side-resize" \|\| selector === "#add-game"/);
  const topRight = library.slice(library.indexOf('$("#top-right").innerHTML'));
  assert.doesNotMatch(topRight.slice(0, topRight.indexOf("document.body.dataset.view")), /data-act="add"/);
  assert.match(library, /esc\(label\)} · \$\{esc\(t\("x\.groupBy"\)\)\}/);
});

test("l'icône Filtres est alignée et la barre du bas garde ses libellés lisibles", () => {
  const css = read("quark-tauri/ui/styles.css");
  assert.match(css, /\.fl\.menu\{margin-top:0\}/);
  assert.match(css, /\.side-foot\{[^}]*align-items:center/);
  assert.match(css, /\.side-foot \.tb\{[^}]*flex:none/);
  assert.match(css, /\.side-foot select\{[^}]*font-size:11\.5px/);
  assert.match(css, /#sort\{flex:0 1 84px\}/);
  assert.match(css, /body\.deck \.fl>\.tb\{[^}]*44px/);
});

test("les notes de version 3.6.1 sont traduites dans les six langues", () => {
  const extra = read("quark-tauri/ui/i18n-extra.js");
  const ru = read("quark-tauri/ui/i18n-ru.js");
  const count = (source, needle) => source.split(needle).length - 1;
  assert.equal(count(extra, "Quark 3.6.1"), 5);
  assert.equal(count(ru, "Quark 3.6.1"), 1);
  assert.doesNotMatch(extra, /Quark 3\.6\.0 (ajoute|adds|añade|fügt|adiciona)/);
  for (const file of readdirSync(new URL("../quark-tauri/ui/", import.meta.url))) {
    if (!file.startsWith("i18n") || !file.endsWith(".js")) continue;
    const source = read(`quark-tauri/ui/${file}`);
    assert.doesNotMatch(source, /"views\./, file);
  }
});
