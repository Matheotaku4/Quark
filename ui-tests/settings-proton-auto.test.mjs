import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const ui = join(dirname(fileURLToPath(import.meta.url)), "..", "quark-tauri", "ui");

test("le réglage Proton est dans l'onglet Général", () => {
  const source = readFileSync(join(ui, "settings.js"), "utf8");
  const start = source.indexOf("appearance: () => [");
  const end = source.indexOf("artworks: () => [");
  assert.ok(start > 0 && end > start);
  const general = source.slice(start, end);
  assert.match(general, /proton_auto_update/);
  assert.match(general, /Update Proton at startup/);
});

test("les libellés Proton ont quatre traductions", () => {
  const context = vm.createContext({ console });
  vm.runInContext(readFileSync(join(ui, "i18n-l10n.js"), "utf8"), context, {
    filename: "i18n-l10n.js",
  });
  const l10n = vm.runInContext("L10N", context);
  for (const key of [
    "Update Proton at startup",
    "Downloads new CachyOS and GE-Proton builds.",
  ]) {
    assert.equal(l10n[key]?.length, 4, key);
    assert.ok(l10n[key].every((value) => value && value !== key), key);
  }
});
