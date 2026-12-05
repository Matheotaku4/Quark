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
