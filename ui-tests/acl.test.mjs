import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const ui = join(root, "quark-tauri", "ui");

function invokedCommands() {
  const calls = new Set();
  for (const file of readdirSync(ui).filter((name) => name.endsWith(".js") && !name.includes("min"))) {
    const source = readFileSync(join(ui, file), "utf8");
    for (const match of source.matchAll(/invoke\(\s*"([^"]+)"/g)) calls.add(match[1]);
  }
  return calls;
}

const calls = invokedCommands();
const build = readFileSync(join(root, "quark-tauri", "build.rs"), "utf8");
const commands = new Set([...build.matchAll(/"([a-z_]+)"/g)].map((match) => match[1]));
const capability = readFileSync(join(root, "quark-tauri", "capabilities", "default.json"), "utf8");
const allowed = new Set(
  [...capability.matchAll(/"allow-([a-z-]+)"/g)].map((match) => match[1].replaceAll("-", "_")),
);

test("chaque commande appelée par l'interface est déclarée dans build.rs", () => {
  assert.deepEqual([...calls].filter((name) => !commands.has(name)), []);
});

test("chaque commande appelée par l'interface est autorisée par la capability", () => {
  assert.deepEqual([...calls].filter((name) => !allowed.has(name)), []);
});
