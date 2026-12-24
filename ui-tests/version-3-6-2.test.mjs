import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("les réglages En jeu sont dans l'onglet In game", () => {
  const settings = read("quark-tauri/ui/settings.js");
  const defaultsStart = settings.indexOf("defaults: () => [");
  const ingameStart = settings.indexOf("ingame: () => [");
  const artworks = settings.indexOf("artworks: () => [");
  assert.ok(defaultsStart > 0 && ingameStart > defaultsStart && artworks > ingameStart);
  const defaults = settings.slice(defaultsStart, ingameStart);
  const ingame = settings.slice(ingameStart, artworks);
  for (const key of ["fps_overlay.enabled", "screenshot_key", "notify_install_done", "notify_save_done", "notify_session_done", "cloud_saves"]) {
    assert.ok(ingame.includes(key), `ingame : ${key}`);
    assert.ok(!defaults.includes(key), `defaults ne doit plus contenir ${key}`);
  }
  const stabsStart = settings.indexOf("const STABS =");
  const stabs = settings.slice(stabsStart, settings.indexOf("];", stabsStart));
  const appearance = stabs.indexOf('"appearance"');
  const defaultsTab = stabs.indexOf('"defaults"');
  const ingameTab = stabs.indexOf('"ingame", "In game", "In game"');
  const artworksTab = stabs.indexOf('"artworks"');
  assert.ok(appearance > 0 && appearance < defaultsTab && defaultsTab < ingameTab && ingameTab < artworksTab);
  assert.match(settings, /ingame: "[^"]*capture screenshot/);
});

test("Performances et outils sont regroupés dans Compatibilité", () => {
  const gs = read("quark-tauri/ui/game-settings.js");
  const tabsStart = gs.indexOf("const tabs = () => [");
  const tabs = gs.slice(tabsStart, gs.indexOf("];", tabsStart));
  assert.doesNotMatch(tabs, /"performance"/);
  assert.match(tabs, /\["compatibility"/);
  assert.match(gs, /data-gs-panel="compatibility">\$\{CompatibilityCard\(\)\}\$\{PerformanceCard\(\)\}<\/section>/);
  assert.doesNotMatch(gs, /data-gs-panel="performance"/);
  assert.match(gs, /function PerformanceCard\(\)/);
  assert.match(gs, /launch\.gamemode/);
  assert.match(gs, /launch\.wine_sync\.ntsync/);
});
