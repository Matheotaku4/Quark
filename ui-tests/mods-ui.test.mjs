import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("../quark-tauri/ui/mods.js", import.meta.url), "utf8");

function load() {
  const context = {
    app: { mods: {}, cfg: {}, sel: "game", tab: "mods" },
    MOD_COLORS: { thunderstore: "#1", gamebanana: "#2", nexus: "#3" },
    esc: (value) => String(value ?? ""),
    L: (fr) => fr,
    t: (key) => ({ "mods.empty": "Aucun mod trouvé pour ce jeu.", "mods.noMatch": "Aucun mod ne correspond à cette recherche." }[key] || key),
    norm: (value) => String(value ?? "").toLowerCase(),
    ic: () => "<svg></svg>",
    locale: () => "fr",
    bt: (error) => String(error),
    document: { addEventListener() {} },
    clearTimeout, setTimeout,
    $$: () => [],
    invoke: async () => { throw new Error("invoke non configuré"); },
  };
  vm.runInNewContext(source, context);
  return context;
}

const report = {
  sources: [
    { id: "thunderstore", label: "Thunderstore", status: "ok", count: 1, detail: "2 packages" },
    { id: "gamebanana", label: "GameBanana", status: "disabled", count: 0, detail: "No mapping" },
    { id: "nexus", label: "Nexus Mods", status: "error", count: 0, detail: "API key missing" },
  ],
  items: [
    { source: "thunderstore", sourceLabel: "Thunderstore", name: "Better UI", author: "dev", version: "1.2", downloads: 1200, summary: "Quality of life", url: "https://example.test/mod", image: null, updated: "2026-01-02T00:00:00Z" },
  ],
  errors: ["Nexus Mods : API key missing"],
  cached: true,
  stale: false,
};

test("le rapport de mods rend les sources, les erreurs et les cartes", () => {
  const context = load();
  const markup = context.modsBody({ id: "game" }, report);
  assert.match(markup, /Thunderstore · 1/);
  assert.match(markup, /modsrc off/);
  assert.match(markup, /modsrc err/);
  assert.match(markup, /Better UI/);
  assert.match(markup, /data-open="https:\/\/example.test\/mod"/);
  assert.match(markup, /Nexus Mods : API key missing/);
  assert.doesNotMatch(markup, /data-mod-source="all"/);
  assert.match(markup, /class="tb modopen"/);
});

test("renderMods lance le chargement une seule fois", async () => {
  const context = load();
  const calls = [];
  context.invoke = async (command, args) => { calls.push([command, args]); return report; };
  context.$ = () => ({ innerHTML: "" });
  context.renderMods({ id: "game" });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(calls.length, 1);
  assert.equal(calls[0][0], "game_mods");
  assert.equal(context.app.mods.report.items.length, 1);
});

test("un rapport vide affiche un message au lieu d'une grille", () => {
  const context = load();
  const markup = context.modsBody({ id: "game" }, { ...report, items: [], errors: [], cached: false });
  assert.match(markup, /Aucun mod trouvé/);
  assert.doesNotMatch(markup, /modgrid/);
});

test("un mod Thunderstore téléchargeable affiche le bouton Installer", () => {
  const context = load();
  const item = { ...report.items[0], downloadUrl: "https://thunderstore.io/package/download/A/B/1.0/", dependencies: ["A-Dep-1.0.0"] };
  const markup = context.modsBody({ id: "game" }, { ...report, items: [item] });
  assert.match(markup, /data-mods-install="0"/);
  assert.match(markup, /Requiert A-Dep-1.0.0/);
});

test("un mod déjà installé propose la désinstallation", () => {
  const context = load();
  const item = { ...report.items[0], installed: true };
  const markup = context.modsBody({ id: "game" }, { ...report, items: [item] });
  assert.match(markup, /data-mods-uninstall="Better UI"/);
  assert.doesNotMatch(markup, /data-mods-install/);
});

test("renderTab demande le rendu des mods et non un chargement silencieux", () => {
  const source = readFileSync(new URL("../quark-tauri/ui/library.js", import.meta.url), "utf8");
  assert.match(source, /app\.tab === "mods"\).*renderMods\(g\)/s);
});

test("un mod GameBanana propose l'installation directe", () => {
  const context = load();
  const item = { ...report.items[0], source: "gamebanana", sourceLabel: "GameBanana", url: "https://gamebanana.com/mods/1" };
  const sources = [report.sources[1], report.sources[0], report.sources[2]];
  const markup = context.modsBody({ id: "game" }, { ...report, sources, items: [item] });
  assert.match(markup, /data-mods-install="0"/);
});
