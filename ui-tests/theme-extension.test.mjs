import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "quark-tauri", "ui");
const read = (name) => readFileSync(join(root, name), "utf8");

test("un thème d'extension porte un badge dans le sélecteur", () => {
  const settings = read("settings.js");
  assert.match(settings, /id\.startsWith\("ext:"\)/);
  assert.match(settings, /class="thx"/);
});

test("le thème d'extension est signalé dès l'accueil", () => {
  assert.match(read("onboarding.js"), /startsWith\("ext:"\)/);
});

test("un thème absent retombe sur le premier disponible", () => {
  const core = read("core.js");
  assert.match(core, /themes\.find\(\(x\) => x\.id === c\.theme\) \|\| app\.data\.themes\[0\]/);
});
