import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import vm from "node:vm";

const ui = new URL("../quark-tauri/ui/", import.meta.url);
const context = vm.createContext({});
vm.runInContext(readFileSync(new URL("icons.js", ui), "utf8"), context);
const IC = vm.runInContext("IC", context);
const ic = vm.runInContext("ic", context);

test("toutes les icônes littérales utilisées existent", () => {
  const names = new Set();
  for (const file of readdirSync(ui).filter((f) => f.endsWith(".js") && f !== "hls.min.js")) {
    const source = readFileSync(new URL(file, ui), "utf8");
    for (const match of source.matchAll(/\bic\(\s*["']([^"']+)["']/g)) names.add(match[1]);
  }
  for (const name of names) assert.ok(IC[name], `icône absente : ${name}`);
});

test("les icônes demandées par la 2.4.4 sont présentes", () => {
  for (const name of ["tag", "check", "lock", "circle-help"]) assert.ok(IC[name], name);
});

test("une icône inconnue tombe sur circle-help", () => {
  assert.match(ic("inconnue"), /circle-help/);
});

test("l'icône du gestionnaire Proton est présente", () => {
  assert.ok(IC.wine);
});
