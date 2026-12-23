import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("les notes de version 3.7.1 restent dans l'historique", () => {
  const changelog = read("CHANGELOG.md");
  assert.match(changelog, /## \[?3\.7\.1\]?/);
  const extra = read("quark-tauri/ui/i18n-extra.js");
  assert.doesNotMatch(extra, /Quark 3\.7\.0 (est une|is a|es una|ist eine|é uma)/);
});

test("les réglages de rétention des instantanés sont exposés", () => {
  const settings = read("quark-tauri/ui/settings.js");
  assert.match(settings, /snapshot_keep/);
  assert.match(settings, /snapshot_max_age_days/);
  const saves = read("quark-tauri/ui/saves.js");
  assert.match(saves, /Espace utilisé/);
  assert.match(saves, /Protected/);
  assert.match(saves, /Unverified/);
});

test("la désinstallation des mods vérifie les fichiers modifiés avant confirmation", () => {
  const mods = read("quark-tauri/ui/mods.js");
  assert.match(mods, /mod_uninstall_modified/);
  assert.match(mods, /mods\.uninstallModifiedConfirm/);
});
