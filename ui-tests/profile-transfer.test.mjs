import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const root = new URL("../", import.meta.url);
const settings = readFileSync(new URL("quark-tauri/ui/settings.js", root), "utf8");
const source = readFileSync(new URL("src/profile.rs", root), "utf8");

test("l'onglet Sauvegardes propose l'export et l'import du profil", () => {
  const start = settings.indexOf("saves: () => [");
  const end = settings.indexOf("providers: () => [");
  assert.ok(start > 0 && end > start);
  const tab = settings.slice(start, end);
  assert.match(tab, /profileCard\(\)/);
  assert.match(settings, /id="pf-bundle"/);
  assert.match(settings, /id="pf-bundle-import"/);
  assert.match(settings, /invoke\("export_migration_bundle"/);
  assert.match(settings, /invoke\("import_migration_bundle"/);
  assert.match(settings, /invoke\("export_profile"/);
  assert.match(settings, /invoke\("read_profile"/);
  assert.match(settings, /invoke\("import_profile"/);
  assert.match(settings, /pick_profile_export_path/);
  assert.match(settings, /pick_profile_import_path/);
});

test("le profil ne peut pas exporter un secret", () => {
  const start = source.indexOf("pub const PORTABLE_SETTINGS");
  const end = source.indexOf("];", start);
  assert.ok(start > 0 && end > start);
  const whitelist = source.slice(start, end);
  for (const key of [
    "sgdb_api_key",
    "rawg_api_key",
    "igdb_client_secret",
    "nexus_api_key",
    "steam_api_key",
    "save_root",
    "default_prefix",
    "default_install_dir",
  ]) {
    assert.doesNotMatch(whitelist, new RegExp(`"${key}"`), key);
  }
  assert.match(whitelist, /"ui_language"/);
  assert.match(whitelist, /"proton_auto_update"/);
});

test("les catégories d'import ont quatre traductions", () => {
  const context = vm.createContext({});
  vm.runInContext(
    readFileSync(new URL("quark-tauri/ui/i18n-l10n.js", root), "utf8"),
    context,
  );
  const l10n = vm.runInContext("L10N", context);
  for (const key of [
    "Settings",
    "Statuses",
    "Notes",
    "Favorites",
    "Tags",
    "Playtime",
    "Import",
    "Export profile",
    "Merge (keep my data)",
    "Replace the selected categories",
  ]) {
    assert.equal(l10n[key]?.length, 4, key);
    assert.ok(l10n[key].every((value) => value.trim()), key);
  }
});
