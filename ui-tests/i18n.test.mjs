import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const ui = join(dirname(fileURLToPath(import.meta.url)), "..", "quark-tauri", "ui");
const context = vm.createContext({ console });

for (const file of ["i18n.js", "i18n-extra.js", "i18n-ru.js"]) {
  vm.runInContext(readFileSync(join(ui, file), "utf8"), context, { filename: file });
}

const i18n = vm.runInContext("I18N", context);

test("les six catalogues se chargent", () => {
  assert.deepEqual(Object.keys(i18n), ["fr", "en", "es", "de", "pt", "ru"]);
});

test("les compléments russes survivent au remplacement du catalogue", () => {
  for (const key of ["pv.count", "web.sites", "scan.capped", "scan.already", "load.title", "saves.removeFolder"]) {
    assert.ok(i18n.ru[key], `clé russe manquante : ${key}`);
  }
});

test("les clés ajoutées existent dans chaque langue", () => {
  for (const lang of ["fr", "en", "es", "de", "pt", "ru"]) {
    for (const key of [
      "scan.capped", "scan.already", "saves.removeFolder",
      "saves.detect", "rawg.search", "installer.run",
      "profile.apply", "maint.title", "tray.recent",
      "igdb.search", "igdb.clientId", "igdb.clientSecret",
      "add.next", "add.add", "add.argsPlaceholder", "add.steamHint", "add.imagesTitle", "add.imagesHint",
      "saves.scanAll", "saves.backupOnStart", "saves.scanTitle", "saves.scanDone",
      "saves.savedFiles", "saves.savedGames", "saves.scanSummary", "saves.scanEmpty",
      "onboarding.saves", "onboarding.saveAuto",
    ]) {
      assert.ok(i18n[lang][key], `${lang} : ${key} manquante`);
    }
  }
});

test("les onglets Mods et Onglets sont traduits partout", () => {
  const core = readFileSync(join(ui, "core.js"), "utf8");
  assert.match(core, /"x\.mods": "Mods"/);
  assert.match(core, /"x\.tabs": "(Onglets|Tabs)"/);
  for (const lang of ["es", "de", "pt", "ru"]) {
    assert.ok(i18n[lang]["x.mods"], `${lang} : x.mods manquante`);
    assert.ok(i18n[lang]["x.tabs"], `${lang} : x.tabs manquante`);
  }
});

test("chaque langue couvre le catalogue français", () => {
  const missing = (lang) => Object.keys(i18n.fr).filter((key) => !(key in i18n[lang]));
  for (const lang of ["en", "es", "de", "pt", "ru"]) {
    assert.deepEqual(missing(lang), [], `${lang} incomplet`);
  }
});
