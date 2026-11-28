import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("../quark-tauri/ui/providers.js", import.meta.url), "utf8");

function load() {
  const context = {
    app: { lang: "fr", cfg: {}, pv: {} },
    document: { addEventListener() {} },
    esc: (value) => String(value ?? ""),
    t: (key) => key,
    ic: () => "<svg></svg>",
    norm: (value) => String(value ?? "").toLowerCase(),
    locale: () => "fr",
  };
  vm.runInNewContext(source, context);
  return context;
}

test("les comptes et les outils de Boutiques & outils se rendent", () => {
  const context = load();
  context.app.pv.data = {
    accounts: [
      {
        id: "steam",
        label: "Steam",
        connected: false,
        detail: "Clé Web API et SteamID64 facultatifs, pour la bibliothèque possédée et les succès.",
        canConnect: true,
        canDisconnect: false,
      },
      {
        id: "epic",
        label: "Epic Games",
        connected: true,
        detail: "Session Legendary",
        canConnect: true,
        canDisconnect: true,
      },
    ],
    tools: [
      { id: "legendary", label: "Legendary", installed: false, version: null },
      { id: "gogdl", label: "gogdl", installed: true, version: "1.1.0" },
    ],
  };

  const markup = context.providersSettings();
  assert.match(markup, /Steam/);
  assert.match(markup, /data-pv="steam-creds"/);
  assert.match(markup, /data-pv="disconnect" data-provider="epic"/);
  assert.match(markup, /data-pv="tool" data-tool="legendary"/);
  assert.match(markup, /gogdl/);
  assert.doesNotMatch(markup, /data-pv="tool" data-tool="gogdl"/);
});

test("une réponse partielle ne casse pas l'onglet", () => {
  const context = load();
  context.app.pv.data = { games: [] };
  const markup = context.providersSettings();
  assert.match(markup, /pv\.accounts/);
  assert.match(markup, /pv\.tools/);
});
