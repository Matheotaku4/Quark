import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("../quark-tauri/ui/styles.css", import.meta.url), "utf8");
test("le bloc Markdown reprend les codes GitHub", () => {
  assert.match(css, /\.md h1\{[^}]*border-bottom/);
  assert.match(css, /\.md pre\{[^}]*background/);
});
