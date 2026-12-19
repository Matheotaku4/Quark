import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

const root = new URL("../", import.meta.url);
const sourceDir = new URL("quark-tauri/src/", root);

function sorted(values) {
  return [...values].sort();
}

function sourceFiles(directory) {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    if (entry.isDirectory()) return sourceFiles(new URL(`${entry.name}/`, directory));
    return entry.name.endsWith(".rs") ? [new URL(entry.name, directory)] : [];
  });
}

function commandNames() {
  const names = new Set();
  for (const file of sourceFiles(sourceDir)) {
    const source = readFileSync(file, "utf8");
    const pattern = /#\[tauri::command\]\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)/g;
    for (const match of source.matchAll(pattern)) names.add(match[1]);
  }
  return names;
}

function buildNames() {
  const source = readFileSync(new URL("quark-tauri/build.rs", root), "utf8");
  const block = source.match(/commands\(&\[([\s\S]*?)\]\)/);
  assert.ok(block, "liste commands(&[...]) introuvable dans build.rs");
  return new Set([...block[1].matchAll(/"([a-z0-9_]+)"/g)].map((match) => match[1]));
}

function permissionNames() {
  const source = readFileSync(new URL("quark-tauri/capabilities/default.json", root), "utf8");
  const capabilities = JSON.parse(source);
  return new Set(
    capabilities.permissions
      .filter((permission) => permission.startsWith("allow-"))
      .map((permission) => permission.slice("allow-".length).replaceAll("-", "_")),
  );
}

test("les commandes Tauri, build.rs et les capacités sont identiques", () => {
  const commands = commandNames();
  assert.deepEqual(sorted(buildNames()), sorted(commands), "build.rs ne correspond pas aux commandes");
  assert.deepEqual(
    sorted(permissionNames()),
    sorted(commands),
    "capabilities/default.json ne correspond pas aux commandes",
  );
});
