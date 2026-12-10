import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const languages = ["es", "de", "pt", "ru"];
const forbidden = ["Quit Quark", "Resident memory", "Uninstall"];

for (const lang of languages) {
  test(`les trois restes anglais nommés sont absents en ${lang}`, () => {
    const data = JSON.parse(
      readFileSync(new URL(`../assets/i18n/${lang}.json`, import.meta.url), "utf8"),
    );
    for (const [key, value] of Object.entries(data)) {
      if (typeof value !== "string") continue;
      for (const word of forbidden) {
        assert.ok(!value.includes(word), `${lang}: ${key} -> ${value}`);
      }
    }
  });
}
