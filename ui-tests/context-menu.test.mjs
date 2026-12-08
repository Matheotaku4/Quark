import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const context = vm.createContext({});
vm.runInContext(readFileSync(new URL("../quark-tauri/ui/context-menu.js", import.meta.url), "utf8"), context);

test("le sous-menu s'ouvre à droite quand la place existe", () => {
  assert.equal(context.QuarkContextMenu.submenuSide(100, 200, 180, 1200), "right");
});

test("le sous-menu bascule à gauche près du bord", () => {
  assert.equal(context.QuarkContextMenu.submenuSide(900, 200, 180, 1200), "left");
});
