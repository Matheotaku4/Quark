import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("les réglages En jeu sont réunis dans Valeurs par défaut", () => {
  const settings = read("quark-tauri/ui/settings.js");
  assert.doesNotMatch(settings, /\bingame\s*:/);
  assert.doesNotMatch(settings, /\["ingame",/);
  const start = settings.indexOf("defaults: () => [");
  const end = settings.indexOf("artworks: () => [");
  assert.ok(start > 0 && end > start);
  const defaults = settings.slice(start, end);
  for (const key of ["screenshot_key", "notify_install_done", "notify_save_done", "notify_session_done", "cloud_saves"]) {
    assert.ok(defaults.includes(key), `defaults : ${key}`);
  }
  const stabsStart = settings.indexOf("const STABS =");
  const stabs = settings.slice(stabsStart, settings.indexOf("];", stabsStart));
  const appearance = stabs.indexOf('"appearance"');
  const defaultsTab = stabs.indexOf('"defaults"');
  const artworks = stabs.indexOf('"artworks"');
  assert.ok(appearance > 0 && appearance < defaultsTab && defaultsTab < artworks);
  assert.match(settings, /defaults: "[^"]*capture screenshot/);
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

test("les notes de version 3.6.2 sont traduites dans les six langues", () => {
  const extra = read("quark-tauri/ui/i18n-extra.js");
  const ru = read("quark-tauri/ui/i18n-ru.js");
  const count = (source, needle) => source.split(needle).length - 1;
  assert.equal(count(extra, "Quark 3.6.2"), 5);
  assert.equal(count(ru, "Quark 3.6.2"), 1);
  assert.doesNotMatch(extra, /Quark 3\.6\.1 (retire|removes|elimina|entfernt|remove)/);
  assert.doesNotMatch(ru, /Quark 3\.6\.1 убирает/);
});
