import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const root = new URL("../", import.meta.url);
const dialogs = readFileSync(new URL("quark-tauri/ui/dialogs.js", root), "utf8");
const settings = readFileSync(new URL("quark-tauri/ui/settings.js", root), "utf8");
const library = readFileSync(new URL("quark-tauri/ui/library.js", root), "utf8");

test("le script d'avant-lancement est réglable par jeu", () => {
  assert.match(dialogs, /launch\.pre_launch_script/);
  assert.match(dialogs, /data-pre="setxkbmap us"/);
  assert.match(dialogs, /data-pre="setxkbmap fr"/);
  assert.match(dialogs, /#pre-script/);
});

test("le script d'avant-lancement a un défaut global", () => {
  assert.match(settings, /default_launch\.pre_launch_script/);
});

test("les succès d'un fichier local ont un libellé lisible", () => {
  assert.match(library, /a\.provider === "local"/);
});
