import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";

const root = new URL("../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const readSource = (path) => {
  const url = new URL(path, root);
  if (statSync(url).isFile()) return readFileSync(url, "utf8");
  const directory = new URL(`${path.replace(/\/$/, "")}/`, root);
  return readdirSync(directory)
    .filter((name) => name.endsWith(".rs"))
    .sort()
    .map((name) => readFileSync(new URL(name, directory), "utf8"))
    .join("\n");
};

const NEW_COMMANDS = [
  "health_check",
  "mod_updates",
  "mod_update",
  "cloud_journal",
  "cloud_snapshots",
  "cloud_snapshot_restore",
];

test("les nouvelles commandes sont enregistrées dans Tauri et autorisées", () => {
  const main = read("quark-tauri/src/main.rs");
  const build = read("quark-tauri/build.rs");
  const capabilities = read("quark-tauri/capabilities/default.json");
  for (const command of NEW_COMMANDS) {
    assert.match(main, new RegExp(`\\b${command}\\b`), `main.rs : ${command}`);
    assert.match(build, new RegExp(`"${command}"`), `build.rs : ${command}`);
    const permission = `"allow-${command.replaceAll("_", "-")}"`;
    assert.ok(capabilities.includes(permission), `capabilities : ${permission}`);
  }
});

test("le backend expose la santé, le journal cloud et les mises à jour de mods", () => {
  const features = readSource("quark-tauri/src/features");
  const extras = readSource("quark-tauri/src/extras");
  const cloud = read("src/providers/cloud_saves.rs");
  const mods = readSource("src/mods");
  assert.match(features, /pub fn health_check\(/);
  assert.match(features, /pub async fn mod_updates\(/);
  assert.match(features, /pub async fn mod_update\(/);
  assert.match(extras, /pub fn cloud_journal\(/);
  assert.match(extras, /pub fn cloud_snapshots\(/);
  assert.match(extras, /pub async fn cloud_snapshot_restore\(/);
  for (const name of ["journal_entries", "append_journal", "list_snapshots", "restore_snapshot"]) {
    assert.match(cloud, new RegExp(`pub fn ${name}\\(`), `cloud_saves.rs : ${name}`);
  }
  for (const name of ["check_updates_report", "apply_update"]) {
    assert.match(mods, new RegExp(`pub fn ${name}\\(`), `mods.rs : ${name}`);
  }
  assert.doesNotMatch(mods, /pub fn check_updates\(/, "les détails de mods restent internes");
  assert.doesNotMatch(mods, /pub fn installed_mods\(/, "les détails de mods restent internes");
});

test("l'interface appelle la santé, le journal cloud et les mises à jour de mods", () => {
  const app = read("quark-tauri/ui/app.js");
  const settings = read("quark-tauri/ui/settings.js");
  const saves = read("quark-tauri/ui/saves.js");
  const mods = read("quark-tauri/ui/mods.js");
  const providers = read("quark-tauri/ui/providers.js");

  assert.match(settings, /invoke\("health_check"/);
  assert.match(settings, /id="health-card"/);
  assert.match(settings, /data-health-fix/);
  assert.match(settings, /data-health-refresh/);
  assert.match(app, /invoke\("health_check"/);
  assert.match(app, /health-banner/);
  assert.match(app, /function renderHealthBanner/);

  assert.match(saves, /invoke\("cloud_journal"/);
  assert.match(saves, /invoke\("cloud_snapshots"/);
  assert.match(saves, /invoke\("cloud_snapshot_restore"/);
  assert.match(saves, /sv-cloud-journal/);
  assert.match(saves, /sv-cloud-snapshots/);
  assert.match(saves, /data-sv-snapshot-restore/);

  assert.match(mods, /invoke\("mod_updates"/);
  assert.match(mods, /invoke\("mod_update"/);
  assert.match(mods, /data-mods-check-updates/);
  assert.match(mods, /data-mods-update=/);
  assert.match(mods, /data-mods-update-all/);

  assert.match(providers, /data-k="steam_auto_import"/);
  assert.doesNotMatch(providers, /\btr\(/);
});

test("la recherche de réglages est cherchable dans les réglages et la palette", () => {
  const settings = read("quark-tauri/ui/settings.js");
  const app = read("quark-tauri/ui/app.js");
  const gameSettings = read("quark-tauri/ui/game-settings.js");
  assert.match(settings, /id="settings-search"/);
  assert.match(settings, /data-settings-clear/);
  assert.match(settings, /function settingsPaletteMatches\(/);
  assert.match(settings, /No setting matches\./);
  assert.match(app, /settingsPaletteMatches/);
  assert.match(gameSettings, /id="gs-search"/);
  assert.match(gameSettings, /filter\(\$\("#gs-search"\)/);
});

test("l'import automatique Steam est désactivable et oublie les jeux retirés", () => {
  const config = read("src/config/settings.rs");
  const providers = readSource("quark-tauri/src/providers");
  const main = read("quark-tauri/src/main.rs");
  const app = read("quark-tauri/ui/app.js");
  assert.match(config, /pub steam_auto_import: bool/);
  assert.match(config, /pub steam_auto_import_ignored: Vec<u32>/);
  assert.match(config, /steam_auto_import: true/);
  assert.match(providers, /pub fn spawn_steam_auto_import\(/);
  assert.match(providers, /steam_auto_import_ignored/);
  assert.match(providers, /quark:\/\/steam-imported/);
  assert.match(main, /remember_ignored_steam_apps\(/);
  assert.match(main, /providers::spawn_steam_auto_import\(/);
  assert.match(app, /quark:\/\/steam-imported/);
});

test("les correctifs d'interface clés sont présents", () => {
  const settings = read("quark-tauri/ui/settings.js");
  const wrapped = read("quark-tauri/ui/wrapped.js");
  const queue = read("quark-tauri/ui/download-queue.js");
  const library = read("quark-tauri/ui/library.js");
  const saves = read("quark-tauri/ui/saves.js");
  assert.match(settings, /data-secret-clear/);
  assert.match(settings, /Key cleared\./);
  assert.match(wrapped, /if \(event\.key === "Escape"\)/);
  assert.match(wrapped, /stopImmediatePropagation/);
  assert.match(queue, /function dismiss\(/);
  assert.match(queue, /function clearDone\(/);
  assert.match(library, /Similar games in your library/);
  assert.doesNotMatch(library, /Players who liked/);
  assert.match(saves, /data-sv-export/);
  assert.match(saves, /firstRun/);
});

test("les instantanés cloud Epic et les erreurs partielles de mods sont couverts", () => {
  const cloud = read("src/providers/cloud_saves.rs");
  const extras = readSource("quark-tauri/src/extras");
  const bridge = read("src/providers/epic_bridge.rs");
  const mods = readSource("src/mods");
  const features = readSource("quark-tauri/src/features");
  const modsUi = read("quark-tauri/ui/mods.js");
  const gameSettings = read("quark-tauri/ui/game-settings.js");
  assert.match(cloud, /pub fn import_snapshot\(/);
  assert.match(cloud, /static SYNC_FILE_LOCK/);
  assert.match(bridge, /pub fn save_target_path\(/);
  assert.match(extras, /fn restore_target_path\(/);
  assert.match(extras, /cloud_save_path\(&record_for_job/);
  assert.match(mods, /pub struct ModUpdateReport/);
  assert.match(mods, /pub fn check_updates_report\(/);
  assert.match(features, /Result<quark::mods::ModUpdateReport, String>/);
  assert.match(modsUi, /updateErrors/);
  assert.ok(gameSettings.includes('provider === "gog" && !path ? "disabled" : ""'));
});

test("la fenêtre Nouveautés annonce la version courante dans les six langues", () => {
  const version = read("Cargo.toml").match(/^version = "([^"]+)"/m)[1];
  const extra = read("quark-tauri/ui/i18n-extra.js");
  const ru = read("quark-tauri/ui/i18n-ru.js");
  const bodies = [
    ...extra.matchAll(/"whatsnew\.body": "([^"]+)"/g),
    ...ru.matchAll(/"whatsnew\.body": "([^"]+)"/g),
  ].map((match) => match[1]);
  assert.equal(bodies.length, 6);
  for (const body of bodies) {
    assert.ok(body.includes(`Quark ${version}`), body);
  }
});
