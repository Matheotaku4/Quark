import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(
  new URL("../quark-tauri/ui/proton-manager.js", import.meta.url),
  "utf8",
);

function load() {
  const context = {
    app: { proton: { rows: [] } },
    document: { querySelector: () => null, querySelectorAll: () => [] },
    t: (key) => key,
    esc: (value) => String(value ?? ""),
    ic: () => "<svg></svg>",
  };
  vm.runInNewContext(source, context);
  return context;
}

test("le gestionnaire affiche les quatre canaux Proton", () => {
  const context = load();
  context.app.proton.rows = [
    { id: "proton", label: "Proton", installed: true, version: "proton-11.0-3", source: "Steam" },
    { id: "experimental", label: "Proton Experimental", installed: false, version: null, source: "Steam" },
    { id: "cachyos", label: "Proton CachyOS", installed: false, version: null, source: "GitHub" },
    { id: "ge", label: "GE-Proton", installed: true, version: "GE-Proton11-17", source: "GitHub" },
  ];
  const markup = vm.runInNewContext("protonRows()", context);
  assert.match(markup, /Proton Experimental/);
  assert.match(markup, /data-proton-install="experimental"/);
  assert.match(markup, /data-proton-install="proton"/);
  assert.match(markup, /data-proton-remove="proton"/);
  assert.match(markup, /data-proton-remove="ge"/);
  assert.match(markup, /proton.installed/);
});

test("le bouton verre de vin est relié à l'action proton", () => {
  const app = readFileSync(new URL("../quark-tauri/ui/app.js", import.meta.url), "utf8");
  assert.match(app, /proton:\s*\(\)\s*=>\s*protonManagerModal\(\)/);
});

test("la modale du gestionnaire s'ouvre", () => {
  let opened = "";
  const context = {
    app: { proton: { rows: [] } },
    document: { querySelector: () => null, querySelectorAll: () => [] },
    $: () => null,
    t: (key) => key,
    esc: (value) => String(value ?? ""),
    ic: () => "<svg></svg>",
    modal: (markup) => { opened = markup; },
    run: async () => {},
    invoke: async () => ({ rows: [] }),
    toast: () => {},
  };
  vm.runInNewContext(source, context);
  context.protonManagerModal();
  assert.match(opened, /proton-rows/);
});
