import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("../quark-tauri/ui/dialogs.js", import.meta.url), "utf8");

function load() {
  const context = {
    app: { lang: "fr", cfg: {}, sel: null },
    document: { addEventListener() {} },
    esc: (value) => String(value ?? ""),
    t: (key) => key,
    ic: () => "<svg></svg>",
    norm: (value) => String(value ?? "").toLowerCase(),
  };
  vm.runInNewContext(source, context);
  return context;
}

test("la liste Steam marque la fiche déjà liée", () => {
  const context = load();
  const markup = context.steamPickList(
    [{ appId: 10, name: "Portal 2", image: null }],
    10,
  );
  assert.match(markup, /data-steam-pick="10"/);
  assert.match(markup, /Portal 2/);
  assert.match(markup, /class="steampick on"/);
});

test("une recherche vide propose un message au lieu d'une liste", () => {
  const context = load();
  assert.match(context.steamPickList([], null), /steam\.none/);
});

const providersSource = readFileSync(new URL("../quark-tauri/ui/providers.js", import.meta.url), "utf8");

test("la synchro Steam importe les jeux repérés sans liste manuelle", async () => {
  const calls = [];
  const context = {
    app: { lang: "fr", cfg: {}, pv: {}, transfers: new Map(), data: { games: [] } },
    document: { addEventListener() {} },
    esc: (value) => String(value ?? ""),
    t: (key) => key,
    ic: () => "<svg></svg>",
    norm: (value) => String(value ?? "").toLowerCase(),
    setTimeout: (fn) => fn(),
    renderTop: () => {},
    renderAll: () => {},
    renderSheet: () => {},
    toast: () => {},
    setGame: () => {},
    game: () => null,
    providersLoad: async () => {},
    invoke: async (cmd, args) => {
      calls.push([cmd, args]);
      if (cmd === "steam_candidates") return [
        { appId: 10, name: "Portal 2", owned: false },
        { appId: 20, name: "Déjà possédé", owned: true },
      ];
      if (cmd === "steam_import") return [{ id: "g1", name: "Portal 2" }];
      if (cmd === "steam_metadata") return 1;
      if (cmd === "bootstrap_data") return { games: [] };
      return null;
    },
  };
  vm.runInNewContext(providersSource, context);
  await context.steamAutoImport();
  const imports = calls.filter(([cmd]) => cmd === "steam_import").map(([, args]) => args.appIds);
  assert.equal(JSON.stringify(imports), JSON.stringify([[10]]));
  const metadata = calls.find(([cmd]) => cmd === "steam_metadata");
  assert.equal(JSON.stringify(metadata?.[1].ids), JSON.stringify(["g1"]));
});
