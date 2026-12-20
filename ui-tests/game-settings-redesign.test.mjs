import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";

const root = new URL("../", import.meta.url);
const gameSettings = readFileSync(new URL("quark-tauri/ui/game-settings.js", root), "utf8");
const dialogs = readFileSync(new URL("quark-tauri/ui/dialogs.js", root), "utf8");
const settingsUi = readFileSync(new URL("quark-tauri/ui/settings.js", root), "utf8");
function readSource(relative) {
  const url = new URL(relative, root);
  if (statSync(url).isFile()) return readFileSync(url, "utf8");
  const directory = new URL(`${relative.replace(/\/$/, "")}/`, root);
  return readdirSync(directory)
    .filter((name) => name.endsWith(".rs"))
    .sort()
    .map((name) => readFileSync(new URL(name, directory), "utf8"))
    .join("\n");
}
const features = readSource("quark-tauri/src/features");
const tauriSrc = readSource("quark-tauri/src");

test("les backends Wine sont sélectionnables par jeu", () => {
  assert.match(gameSettings, /launch\.wine_sync\.esync/);
  assert.match(gameSettings, /launch\.wine_sync\.fsync/);
  assert.match(gameSettings, /launch\.wine_sync\.ntsync/);
  assert.match(gameSettings, /wine_sync/);
  assert.match(gameSettings, /mangohud_options/);
});

test("la fiche charge, sauvegarde et choisit un préfixe via Tauri", () => {
  assert.match(gameSettings, /invoke\("load_game_settings"/);
  assert.match(gameSettings, /invoke\("save_game_settings"/);
  assert.match(gameSettings, /invoke\("pick_folder"/);
  assert.doesNotMatch(gameSettings, /pick_prefix_folder/);
  assert.doesNotMatch(features, /pick_prefix_folder/);
  assert.match(features, /pub async fn load_game_settings/);
  assert.match(features, /pub fn save_game_settings/);
  assert.match(tauriSrc, /pub async fn pick_folder/);
});

test("les valeurs héritées restent réinitialisables", () => {
  assert.match(gameSettings, /quarkDefaults/);
  assert.match(gameSettings, /quarkInherited/);
  assert.match(gameSettings, /data-gs-default/);
});

test("les onglets vides restent hérités à la sauvegarde", () => {
  assert.match(gameSettings, /tabs: Array\.isArray\(s\.raw\.tabs\) \? s\.raw\.tabs : \[\]/);
});

test("la fermeture demande confirmation si des changements existent", () => {
  assert.match(gameSettings, /function requestClose\(\)/);
  assert.match(gameSettings, /id="gs-confirm"/);
  assert.match(gameSettings, /data-gs-action="discard"/);
});

test("la recherche de réglages est disponible dans la fiche de jeu et les réglages", () => {
  assert.match(gameSettings, /id="gs-search"/);
  assert.doesNotMatch(gameSettings, /data-gs-panel="global"/);
  assert.doesNotMatch(gameSettings, /data-gs-panel="images"/);
  assert.match(gameSettings, /data-gs-panel="mangohud"/);
  assert.match(settingsUi, /id="settings-search"/);
  assert.match(settingsUi, /function settingsPaletteMatches\(/);
  assert.doesNotMatch(settingsUi, /id="sq"/);
});

test("les menus Images et Réglages globaux suivent le thème des réglages de jeu", () => {
  assert.match(dialogs, /class="gs-main/);
  assert.match(dialogs, /\["images", "image"/);
  assert.match(settingsUi, /<nav class="snav"/);
  assert.match(settingsUi, /ic\(icon\)/);
});

test("les téléchargements ont leur page à droite de la bibliothèque", () => {
  const libraryUi = readFileSync(new URL("quark-tauri/ui/library.js", root), "utf8");
  const providersUi = readFileSync(new URL("quark-tauri/ui/providers.js", root), "utf8");
  assert.match(libraryUi, /\["downloads", "pv.transfers"\]/);
  assert.doesNotMatch(libraryUi, /data-act="transfers"/);
  assert.match(providersUi, /function renderDownloads/);
  assert.match(providersUi, /if \(\$\("#queue-list"\)\) paintQueueModal\(\);/);
});

test("l'ancienne modale de réglages a été retirée", () => {
  assert.doesNotMatch(dialogs, /function gameSettingsModal/);
  assert.match(dialogs, /async function updatesModal/);
});
