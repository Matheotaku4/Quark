import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const ui = join(dirname(fileURLToPath(import.meta.url)), "..", "quark-tauri", "ui");
const context = vm.createContext({ console });

for (const file of ["i18n.js", "i18n-extra.js", "i18n-ru.js"]) {
  vm.runInContext(readFileSync(join(ui, file), "utf8"), context, { filename: file });
}

// core.js exécute des effets de bord Tauri ; seuls ses blocs x.* sont évalués.
const core = readFileSync(join(ui, "core.js"), "utf8");
for (const match of core.matchAll(/Object\.assign\(I18N\.(?:fr|en),\s*\{[\s\S]*?\n\}\);/g)) {
  vm.runInContext(match[0], context, { filename: "core.js" });
}

for (const file of ["i18n-l10n.js", "i18n-backend.js"]) {
  vm.runInContext(readFileSync(join(ui, file), "utf8"), context, { filename: file });
}

const i18n = vm.runInContext("I18N", context);
const l10n = vm.runInContext("L10N", context);
const backend = vm.runInContext("BACKEND_L10N", context);

function usedKeys() {
  const keys = new Set();
  const files = readdirSync(ui).filter(
    (file) => file.endsWith(".js") && file !== "hls.min.js" && !file.startsWith("i18n"),
  );
  for (const file of files) {
    const source = readFileSync(join(ui, file), "utf8");
    for (const match of source.matchAll(/\bt\(\s*(["'`])([^"'`$]+)\1\s*\)/g)) {
      if (!match[2].endsWith(".")) keys.add(match[2]);
    }
  }
  return [...keys].sort();
}

test("chaque clé littérale utilisée par l'interface existe dans les six langues", () => {
  for (const key of usedKeys()) {
    for (const lang of ["fr", "en", "es", "de", "pt", "ru"]) {
      assert.ok(i18n[lang][key], `${lang} : clé utilisée manquante « ${key} »`);
    }
  }
});

test("les clés x.* utilisées dans les variables sont traduites", () => {
  for (const key of ["x.useDefault", "x.envInherited", "x.envCustom"]) {
    for (const lang of ["fr", "en", "es", "de", "pt", "ru"]) {
      assert.ok(i18n[lang][key], `${lang} : ${key} manquante`);
    }
  }
});

function usedLegacyKeys() {
  const keys = new Set();
  const files = readdirSync(ui).filter(
    (file) => file.endsWith(".js") && file !== "hls.min.js" && !file.startsWith("i18n"),
  );
  const call = /\bL\(\s*(["'`])((?:\\.|(?!\1).)*)\1\s*,\s*(["'`])((?:\\.|(?!\3).)*)\3/g;
  for (const file of files) {
    const source = readFileSync(join(ui, file), "utf8");
    for (const match of source.matchAll(call)) keys.add(match[4]);
  }
  return [...keys].sort();
}

test("chaque libellé L(fr,en) utilisé a quatre traductions", () => {
  for (const key of usedLegacyKeys()) {
    assert.ok(Array.isArray(l10n[key]), `L10N « ${key} » absente`);
    assert.equal(l10n[key].length, 4, `L10N « ${key} » : ${l10n[key].length} traductions`);
  }
});

test("L10N contient exactement quatre traductions non vides par entrée", () => {
  for (const [key, values] of Object.entries(l10n)) {
    assert.equal(values.length, 4, `L10N « ${key} » : ${values.length} traductions`);
    for (const value of values) assert.ok(String(value).trim(), `L10N « ${key} » : valeur vide`);
  }
});

test("BACKEND_L10N contient exactement cinq traductions non vides par entrée", () => {
  for (const [key, values] of Object.entries(backend)) {
    assert.equal(values.length, 5, `BACKEND_L10N « ${key} » : ${values.length} traductions`);
    for (const value of values) assert.ok(String(value).trim(), `BACKEND_L10N « ${key} » : valeur vide`);
  }
});
