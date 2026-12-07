import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("../quark-tauri/ui/library.js", import.meta.url), "utf8");

function load() {
  const context = {
    app: { cfg: {}, pv: { data: { games: [] } }, homeRandom: null, data: { games: [] } },
    document: { addEventListener() {} },
    esc: (value) => String(value ?? ""),
    t: (key, values) => `${key}:${values?.hours ?? ""}`,
    hrs: (hours) => `${hours} h`,
  };
  vm.runInNewContext(source, context);
  return context;
}

test("la barre HowLongToBeat couvre 0 à la durée completionniste", () => {
  const context = load();
  const markup = context.hltbBar({ main: 10, mainExtra: 20, completionist: 40 }, 20 * 3600);
  assert.match(markup, /hltb-seg main" style="width:25%/);
  assert.match(markup, /hltb-seg extra" style="left:25%;width:25%/);
  assert.match(markup, /hltb-seg compl" style="left:50%;width:50%/);
  assert.match(markup, /hltb-dot" style="left:50%/);
});

test("le repère de temps reste dans la barre au-delà de la durée totale", () => {
  const context = load();
  const markup = context.hltbBar({ main: 10, completionist: 40 }, 80 * 3600);
  assert.match(markup, /hltb-dot" style="left:100%/);
});

test("sans durée connue, la barre affiche un tiret", () => {
  const context = load();
  assert.match(context.hltbBar({}, 3600), /—/);
});
