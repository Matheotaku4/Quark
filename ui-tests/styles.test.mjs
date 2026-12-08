import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("../quark-tauri/ui/styles.css", import.meta.url), "utf8");

test("les boutons secondaires ont un fond et une bordure visibles", () => {
  assert.match(css, /\.btn\.sec\{[^}]*background:color-mix/);
  assert.match(css, /\.btn\.sec\{[^}]*box-shadow:inset 0 0 0 1px color-mix/);
});

test("les icônes PNG sont transparentes et remplissent leur carré", () => {
  assert.match(css, /\.ico:has\(img\)\{[^}]*background:transparent/);
  assert.match(css, /\.ico img\{[^}]*object-fit:cover/);
});
