import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("../quark-tauri/ui/providers.js", import.meta.url), "utf8");
const queue = readFileSync(new URL("../quark-tauri/ui/download-queue.js", import.meta.url), "utf8");

function load() {
  const store = new Map();
  const context = {
    app: { lang: "fr", cfg: {}, pv: {} },
    document: { addEventListener() {} },
    localStorage: { getItem: (key) => store.get(key) ?? null, setItem: (key, value) => store.set(key, String(value)) },
    invoke: async () => ({}),
    esc: (value) => String(value ?? ""),
    t: (key) => key,
    ic: () => "<svg></svg>",
    norm: (value) => String(value ?? "").toLowerCase(),
    locale: () => "fr",
  };
  vm.runInNewContext(queue, context);
  vm.runInNewContext(source, context);
  return context;
}

test("les comptes et les outils de Boutiques & outils se rendent", () => {
  const context = load();
  context.app.pv.data = {
    accounts: [
      {
        id: "epic",
        label: "Epic Games",
        connected: true,
        detail: "Session epicdl",
        canConnect: true,
        canDisconnect: true,
      },
    ],
    tools: [
      { id: "gogdl", label: "gogdl", installed: true, version: "1.1.0" },
      { id: "ludusavi", label: "Ludusavi", installed: false, version: null },
    ],
    epicLoginUrl: "https://www.epicgames.com/id/login",
  };

  const markup = context.providersSettings();
  assert.match(markup, /data-pv="steam-import"/);
  assert.match(markup, /pv\.steamLaunchHint/);
  assert.doesNotMatch(markup, /steam_api_key|steam_id64|Web API/);
  assert.match(markup, /data-pv="disconnect" data-provider="epic"/);
  assert.match(markup, /data-pv="tool" data-tool="ludusavi"/);
  assert.match(markup, /gogdl/);
  assert.doesNotMatch(markup, /data-pv="tool" data-tool="gogdl"/);
  assert.doesNotMatch(markup, /legendary/i);
});

test("une réponse partielle ne casse pas l'onglet", () => {
  const context = load();
  context.app.pv.data = { games: [] };
  const markup = context.providersSettings();
  assert.match(markup, /pv\.accounts/);
  assert.match(markup, /pv\.tools/);
});

test("la réparation est proposée pour Epic et GOG installés, pas pour itch.io", () => {
  const context = load();
  context.app.pv.updates = new Map();
  const epic = context.pvActions({ provider: "epic", productId: "1", installState: "installed", title: "Epic" });
  const gog = context.pvActions({ provider: "gog", productId: "2", installState: "installed", title: "GOG" });
  const itch = context.pvActions({ provider: "itch", productId: "3", installState: "installed", title: "Itch" });
  assert.match(epic, /data-pv="repair"/);
  assert.match(gog, /data-pv="repair"/);
  assert.doesNotMatch(itch, /data-pv="repair"/);
});

test("un avertissement de synchronisation partielle est affiché sans bloquer la page", () => {
  const context = load();
  context.app.pv.data = {
    games: [],
    accounts: [],
    tools: [],
    warnings: [{ provider: "epic", code: "installed_sync_failed", message: "Installations Epic non actualisées" }],
  };
  const markup = context.renderMyGames();
  assert.match(markup, /class="sline warn"/);
  assert.match(markup, /data-pv-warning="installed_sync_failed"/);
  assert.match(markup, /Installations Epic non actualisées/);
  const settings = context.providersSettings();
  assert.match(settings, /data-pv-warning="installed_sync_failed"/);
});
