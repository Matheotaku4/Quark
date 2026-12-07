import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const ui = join(dirname(fileURLToPath(import.meta.url)), "..", "quark-tauri", "ui");
const context = vm.createContext({ console });
vm.runInContext(readFileSync(join(ui, "i18n-l10n.js"), "utf8"), context, { filename: "i18n-l10n.js" });
const l10n = vm.runInContext("L10N", context);
const langs = vm.runInContext("L10N_LANGS", context);
const sources = readdirSync(ui)
  .filter((file) => file.endsWith(".js") && !["hls.min.js", "i18n.js", "i18n-extra.js", "i18n-ru.js", "i18n-l10n.js"].includes(file))
  .map((file) => readFileSync(join(ui, file), "utf8"));

test("chaque libellé L(fr, en) a quatre traductions", () => {
  const pattern = /\bL\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"/g;
  const seen = new Set();
  for (const source of sources) {
    for (const match of source.matchAll(pattern)) seen.add(match[2]);
  }
  assert.ok(seen.size > 100, `seulement ${seen.size} libellés trouvés`);
  for (const english of seen) {
    const values = l10n[english];
    assert.ok(Array.isArray(values), `traduction manquante : ${english}`);
    assert.equal(values.length, langs.length, `${english} : nombre de langues`);
    for (const value of values) assert.ok(value.trim(), `${english} : traduction vide`);
  }
});

test("plus aucun L() dynamique", () => {
  for (const source of sources) assert.doesNotMatch(source, /\bL\(`/);
});

test("L10N ne contient que des clés utilisées", () => {
  const pattern = /\bL\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"/g;
  const used = new Set();
  for (const source of sources) {
    for (const match of source.matchAll(pattern)) used.add(match[2]);
  }
  for (const key of Object.keys(l10n)) assert.ok(used.has(key), `clé inutilisée : ${key}`);
});

test("les erreurs backend ont cinq traductions", () => {
  const context = vm.createContext({ console });
  vm.runInContext(readFileSync(join(ui, "i18n-backend.js"), "utf8"), context, { filename: "i18n-backend.js" });
  const exact = vm.runInContext("BACKEND_L10N", context);
  const prefixes = vm.runInContext("BACKEND_PREFIX", context);
  const count = vm.runInContext("BACKEND_LANGS.length", context);
  assert.ok(Object.keys(exact).length >= 40, `seulement ${Object.keys(exact).length} erreurs exactes`);
  for (const [message, values] of Object.entries(exact)) {
    assert.equal(values.length, count, `${message} : nombre de langues`);
    for (const value of values) assert.ok(value.trim(), `${message} : traduction vide`);
  }
  for (const [prefix, values] of prefixes) {
    assert.equal(values.length, count, `${prefix} : nombre de langues`);
    for (const value of values) assert.ok(value.trim(), `${prefix} : traduction vide`);
  }
});
