import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("les notes de version 3.7.0 sont traduites dans les six langues", () => {
  const extra = read("quark-tauri/ui/i18n-extra.js");
  const ru = read("quark-tauri/ui/i18n-ru.js");
  const count = (source, needle) => source.split(needle).length - 1;
  assert.equal(count(extra, "Quark 3.7.0"), 5);
  assert.equal(count(ru, "Quark 3.7.0"), 1);
  assert.doesNotMatch(extra, /Quark 3\.6\.3 (ajoute|adds|añade|fügt|adiciona)/);
  assert.doesNotMatch(ru, /Quark 3\.6\.3 добавляет/);
});
