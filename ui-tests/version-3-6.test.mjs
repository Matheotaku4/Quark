import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("les commandes 3.6 sont déclarées, autorisées et appelées", () => {
  const main = read("quark-tauri/src/main.rs");
  const build = read("quark-tauri/build.rs");
  const capabilities = read("quark-tauri/capabilities/default.json");
  const ui = read("quark-tauri/ui/settings.js");
  for (const command of [
    "extensions_site_enabled",
    "extensions_test_site",
    "extensions_import_file",
    "duplicate_games",
    "merge_games",
  ]) {
    assert.match(main, new RegExp(`\\b${command}\\b`), `main.rs : ${command}`);
    assert.match(build, new RegExp(`"${command}"`), `build.rs : ${command}`);
    assert.ok(capabilities.includes(`"allow-${command.replaceAll("_", "-")}"`), `capabilities : ${command}`);
    assert.ok(ui.includes(`invoke("${command}"`), `settings.js : ${command}`);
  }
});

test("les sites d'extension se désactivent, se testent et s'importent", () => {
  const ui = read("quark-tauri/ui/settings.js");
  const core = read("src/extensions.rs");
  assert.match(ui, /data-ext-site=/);
  assert.match(ui, /data-ext-test=/);
  assert.match(ui, /id="ext-import"/);
  assert.match(core, /pub fn add_local_file\(/);
  assert.match(core, /fn statuses\([\s\S]{0,160}disabled: &\[String\]/);
});

test("les vues enregistrées et les doublons sont câblés", () => {
  const library = read("quark-tauri/ui/library.js");
  const settings = read("quark-tauri/ui/settings.js");
  const config = read("src/config/settings.rs");
  assert.match(library, /id="view-select"/);
  assert.match(library, /id="view-name"/);
  assert.match(library, /id="view-save"/);
  assert.match(library, /id="view-delete"/);
  assert.match(library, /library_views/);
  assert.match(settings, /id="dups"/);
  assert.match(settings, /data-dup-keep=/);
  assert.match(settings, /data-dup-merge=/);
  assert.match(settings, /renderDuplicates/);
  assert.match(config, /pub library_views: Vec<SavedView>/);
  assert.match(config, /pub disabled_sites: Vec<String>/);
});

test("les traductions 3.6 couvrent les six langues", () => {
  const extra = read("quark-tauri/ui/i18n-extra.js");
  const ru = read("quark-tauri/ui/i18n-ru.js");
  const count = (source, needle) => source.split(needle).length - 1;
  for (const key of ["views.label", "views.saved", "maint.duplicates", "maint.mergeConfirm", "maint.dupExe", "maint.keep"]) {
    assert.equal(count(extra, `"${key}"`), 6, `i18n-extra.js : ${key}`);
  }
  for (const key of ["ext.test", "ext.import", "ext.imported"]) {
    assert.equal(count(extra, `"${key}"`), 5, `i18n-extra.js : ${key}`);
    assert.equal(count(ru, `"${key}"`), 1, `i18n-ru.js : ${key}`);
  }
});

test("les limites du flux et l'import local sont documentés", () => {
  const docs = read("docs/extensions/README.md");
  assert.match(docs, /256 étapes/);
  assert.match(docs, /32 requêtes\s+HTTP/);
  assert.match(docs, /64 éléments/);
  assert.match(docs, /cache/i);
  assert.match(docs, /Importer un fichier/);
});
