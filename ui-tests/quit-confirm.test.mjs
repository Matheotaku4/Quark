import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const root = new URL("../", import.meta.url);
const app = readFileSync(new URL("quark-tauri/ui/app.js", root), "utf8");
const i18n = readFileSync(new URL("quark-tauri/ui/i18n-extra.js", root), "utf8");

test("la fermeture demande confirmation pour les parties et les installations", () => {
  assert.match(app, /function quitConfirm\(payload\)/);
  assert.match(app, /payload\?\.sessions/);
  assert.match(app, /payload\?\.installers/);
  assert.match(app, /quit\.body/);
  assert.match(app, /invoke\("quit_app"\)/);
});

test("le dialogue de fermeture est traduit dans les six langues", () => {
  for (const key of ["quit.title", "quit.body", "quit.confirm"]) {
    const matches = i18n.match(new RegExp(`"${key}"`, "g")) || [];
    assert.equal(matches.length, 6, key);
  }
});
