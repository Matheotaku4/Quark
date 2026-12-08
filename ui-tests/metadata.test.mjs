import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const context = vm.createContext({});
vm.runInContext(readFileSync(new URL("../quark-tauri/ui/metadata.js", import.meta.url), "utf8"), context);

test("un jeu Steam ne propose pas RAWG", () => {
  assert.equal(context.QuarkMetadata.state({ steamAppId: 1 }), "hidden");
});

test("un identifiant RAWG déjà présent propose une actualisation", () => {
  assert.equal(context.QuarkMetadata.state({ rawgId: 42 }), "refresh");
  assert.equal(context.QuarkMetadata.state({ igdbId: 7 }), "refresh");
});

test("sans identifiant mais avec une clé, on propose la liaison", () => {
  assert.equal(context.QuarkMetadata.state({}, { rawg_api_key_set: true }), "link");
});
