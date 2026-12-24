import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const root = new URL("../", import.meta.url);
const cacheSource = readFileSync(new URL("quark-tauri/ui/cache.js", root), "utf8");

function loadCache() {
  const context = vm.createContext({});
  vm.runInContext(cacheSource, context, { filename: "cache.js" });
  return context;
}

test("le cache UI est borné et évince les entrées les plus anciennes", () => {
  const context = loadCache();
  let store = {};
  let now = 1000;
  const cache = context.QuarkCache.create(() => store, () => now, 3, 1000);
  assert.deepEqual(cache.put("media", "a", { id: "a" }), { id: "a" });
  cache.put("media", "b", { id: "b" });
  cache.put("media", "c", { id: "c" });
  assert.deepEqual(cache.get("media", "a"), { id: "a" });
  // a vient d'être relu : c'est b, le plus ancien, qui doit sortir.
  cache.put("media", "d", { id: "d" });
  assert.equal(cache.get("media", "b"), undefined);
  assert.deepEqual(cache.get("media", "a"), { id: "a" });
  assert.deepEqual(cache.get("media", "d"), { id: "d" });
  assert.equal(Object.keys(store.media).length, 3);
  assert.equal(cache.put("media", "z", 0), 0);
  assert.equal(cache.has("media", "z"), true);
  assert.equal(cache.get("media", "z"), 0);
});

test("le cache UI expire, se supprime et accepte un TTL par entrée", () => {
  const context = loadCache();
  const store = {};
  let now = 0;
  const cache = context.QuarkCache.create(() => store, () => now, 4, 1000);
  cache.put("news", "jeu", ["article"]);
  cache.put("news", "court", ["article"], 100);
  now = 101;
  assert.equal(cache.get("news", "court"), undefined);
  assert.deepEqual(cache.get("news", "jeu"), ["article"]);
  now = 1001;
  assert.equal(cache.get("news", "jeu"), undefined);
  assert.deepEqual(Object.keys(store.news), []);
  cache.put("ach", "jeu", { total: 1 });
  cache.remove("ach", "jeu");
  assert.equal(cache.get("ach", "jeu"), undefined);
  cache.put("ach", "jeu2", { total: 2 });
  // Le changement de stockage (clearCaches remplace app.cache) est suivi.
  const reloaded = {};
  const second = context.QuarkCache.create(() => reloaded, () => now, 4, 1000);
  assert.equal(second.get("ach", "jeu2"), undefined);
  second.put("ach", "jeu3", { total: 3 });
  assert.deepEqual(second.get("ach", "jeu3"), { total: 3 });
});

test("les caches de l'interface passent par le cache borné et le rendu périodique est conditionnel", () => {
  const core = readFileSync(new URL("quark-tauri/ui/core.js", root), "utf8");
  const html = readFileSync(new URL("quark-tauri/ui/index.html", root), "utf8");
  const library = readFileSync(new URL("quark-tauri/ui/library.js", root), "utf8");
  const app = readFileSync(new URL("quark-tauri/ui/app.js", root), "utf8");
  assert.ok(html.includes('<script src="cache.js"></script>'));
  assert.ok(html.indexOf('<script src="cache.js"></script>') < html.indexOf('<script src="core.js"></script>'));
  assert.match(core, /QuarkCache\.create\(\(\) => app\.cache\)/);
  assert.match(core, /const cacheGet =/);
  assert.match(core, /const cachePut =/);
  assert.match(core, /const clearCaches = \(\) => \{ app\.cache = \{\}; \}/);
  assert.match(core, /function setRunning\(list\)/);
  assert.match(core, /return runningSignature\(next\) !== previous/);
  assert.doesNotMatch(library, /app\.cache\.[a-z]+ \|\|= \{\}/);
  assert.match(library, /cachePut\("media", g\.id, m\)/);
  assert.match(library, /cachePut\("shots", g\.id, shots\)/);
  assert.match(library, /cachePut\("ach", g\.id, a\)/);
  assert.match(library, /cachePut\("extmeta", g\.id, data\)/);
  assert.match(library, /cacheDelete\("extmeta", g\.id\)/);
  assert.doesNotMatch(app, /delete \(app\.cache/);
  assert.match(app, /cacheDelete\("shots", app\.sel\)/);
  assert.match(app, /const changed = setRunning\(await invoke\("running_games"\)\); if \(changed && app\.view === "library"\) renderList\(\)/);
});
