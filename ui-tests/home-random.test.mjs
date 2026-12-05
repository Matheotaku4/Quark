import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("../quark-tauri/ui/library.js", import.meta.url), "utf8");

function load() {
  const context = {
    app: { cfg: {}, pv: { data: { games: [] } }, homeRandom: null, data: { games: [] } },
    PV_LABEL: { epic: "Epic Games", gog: "GOG", itch: "itch.io" },
    PV_COLOR: { epic: "#fff", gog: "#b56cff", itch: "#fa5c5c" },
    esc: (value) => String(value ?? ""),
    t: (key) => key,
    norm: (value) => String(value ?? "").toLowerCase(),
    locale: () => "fr",
    SORTS: { recent: () => 0, added: () => 0, playtime: () => 0, favorites: () => 0 },
    accent: () => "",
    hm: () => "",
    rel: () => "",
    ic: () => "",
    document: { addEventListener() {} },
  };
  vm.runInNewContext(source, context);
  return context;
}

test("l'accueil tire des jeux de Mes jeux sans Steam", () => {
  const context = load();
  context.app.pv.data.games = [
    { provider: "steam", productId: "10", title: "Steam game" },
    ...Array.from({ length: 12 }, (_, i) => ({ provider: "gog", productId: String(i), title: `GOG ${i}` })),
  ];
  const picked = context.homeRandomGames();
  assert.equal(picked.length, 8);
  assert.ok(picked.every((game) => game.provider !== "steam"));
  assert.deepEqual(context.homeRandomGames(), picked);
});

test("une vignette de Mes jeux porte le fournisseur et le produit", () => {
  const context = load();
  const markup = context.homeProviderTile({ provider: "gog", productId: "42", title: "Baldur's Gate 3", coverUrl: null });
  assert.match(markup, /data-pv-home/);
  assert.match(markup, /data-provider="gog"/);
  assert.match(markup, /data-product="42"/);
  assert.match(markup, /Baldur&#39;s Gate 3|Baldur's Gate 3/);
});

test("l'accueil affiche les jeux de Mes jeux même sans bibliothèque locale", () => {
  const context = load();
  context.app.pv.data.games = [
    { provider: "epic", productId: "epic-1", title: "Alan Wake 2", coverUrl: null },
  ];
  const markup = context.renderHome();
  assert.match(markup, /x\.discover/);
  assert.match(markup, /data-pv-home/);
  assert.match(markup, /Alan Wake 2/);
});
