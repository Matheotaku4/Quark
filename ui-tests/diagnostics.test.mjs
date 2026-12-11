import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const root = new URL("../", import.meta.url);
const settings = readFileSync(new URL("quark-tauri/ui/settings.js", root), "utf8");
const core = readFileSync(new URL("src/diagnostics.rs", root), "utf8");

test("À propos propose de générer, copier et enregistrer le rapport", () => {
  assert.match(settings, /id="doctor-run"/);
  assert.match(settings, /id="doctor-copy"/);
  assert.match(settings, /id="doctor-save"/);
  assert.match(settings, /invoke\("doctor_report"/);
  assert.match(settings, /invoke\("save_doctor_report"/);
});

test("le rapport de diagnostic est expurgé côté cœur", () => {
  assert.match(core, /sgdb_api_key/);
  assert.match(core, /redact_path/);
  assert.match(core, /pub fn render_text/);
  assert.doesNotMatch(core, /pub (sgdb_api_key|steam_api_key|steam_id64): String/);
});

test("les libellés du diagnostic ont quatre traductions", () => {
  const context = vm.createContext({});
  vm.runInContext(
    readFileSync(new URL("quark-tauri/ui/i18n-l10n.js", root), "utf8"),
    context,
  );
  const l10n = vm.runInContext("L10N", context);
  for (const key of [
    "Diagnostics",
    "Generate report",
    "No report generated.",
    "Copy",
    "Save",
    "Version, session, graphics driver, tools and provider status. No secret is included.",
  ]) {
    assert.equal(l10n[key]?.length, 4, key);
    assert.ok(l10n[key].every((value) => value.trim()), key);
  }
});
