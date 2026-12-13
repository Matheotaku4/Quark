import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const source = readFileSync(new URL("../quark-tauri/ui/download-queue.js", import.meta.url), "utf8");

function load(initial = []) {
  const storage = new Map();
  if (initial.length) storage.set("quark.downloads.queue.v1", JSON.stringify(initial));
  const calls = [];
  const context = vm.createContext({
    console,
    setTimeout,
    invoke: async (...args) => { calls.push(args); return {}; },
    localStorage: {
      getItem: (key) => storage.get(key) ?? null,
      setItem: (key, value) => storage.set(key, String(value)),
    },
  });
  vm.runInContext(source, context);
  return { queue: vm.runInContext("QuarkQueue", context), storage, calls };
}

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

test("une seule installation tourne et l'ordre de la file est conservé", async () => {
  const { queue, storage } = load();
  const ran = [];
  queue.setRunner(async (entry) => {
    ran.push(entry.productId);
    await wait(20);
  });
  queue.enqueue({ provider: "gog", productId: "a", title: "A" });
  queue.enqueue({ provider: "gog", productId: "b", title: "B" });
  await wait(900);
  assert.deepEqual(ran, ["a", "b"]);
  assert.equal(queue.items().every((entry) => entry.state === "done"), true);
  assert.match(storage.get("quark.downloads.queue.v1"), /"productId":"b"/);
  // Une réinstallation ou une mise à jour du même jeu doit repartir.
  queue.enqueue({ provider: "gog", productId: "a", title: "A", update: true });
  await wait(450);
  assert.deepEqual(ran, ["a", "b", "a"]);
  assert.equal(queue.items().find((entry) => entry.productId === "a").update, true);
});

test("la priorité passe devant et la pause conserve l'entrée", async () => {
  const { queue } = load();
  const ran = [];
  let release;
  queue.setRunner(async (entry) => {
    ran.push(entry.productId);
    if (entry.productId === "first") await new Promise((resolve) => { release = resolve; });
  });
  queue.enqueue({ provider: "gog", productId: "first", title: "First" });
  queue.enqueue({ provider: "gog", productId: "low", title: "Low", priority: 0 });
  queue.enqueue({ provider: "gog", productId: "high", title: "High", priority: 4 });
  queue.enqueue({ provider: "epic", productId: "paused", title: "Paused" });
  queue.pause("epic:paused");
  assert.equal(queue.state("epic:paused"), "paused");
  release();
  await wait(800);
  assert.deepEqual(ran, ["first", "high", "low"]);
  queue.resume("epic:paused");
  await wait(400);
  assert.equal(queue.state("epic:paused"), "done");
});

test("un redémarrage remet les tâches interrompues en attente", async () => {
  const { queue } = load([
    { provider: "gog", productId: "x", title: "X", state: "running", addedAt: 1 },
  ]);
  assert.equal(queue.state("gog:x"), "running");
  const ran = [];
  queue.setRunner(async (entry) => { ran.push(entry.productId); });
  queue.resumeAfterRestart();
  await wait(1500);
  assert.deepEqual(ran, ["x"]);
  assert.equal(queue.state("gog:x"), "done");
});

test("la file conserve la langue, les DLC et le mode réparation", async () => {
  const { queue } = load();
  let seen = null;
  queue.setRunner(async (entry) => { seen = entry; });
  queue.enqueue({ provider: "gog", productId: "g", title: "G", language: "fr-FR", dlcs: ["1", "2"] });
  await wait(900);
  assert.equal(seen.language, "fr-FR");
  assert.deepEqual(seen.dlcs, ["1", "2"]);
  queue.enqueue({ provider: "gog", productId: "g", title: "G", repair: true });
  await wait(900);
  assert.equal(seen.repair, true);
  assert.equal(seen.update, false);
  // Une réparation sans choix explicite garde la langue et les DLC du jeu.
  queue.enqueue({ provider: "gog", productId: "r", title: "R", repair: true });
  await wait(900);
  assert.equal(seen.repair, true);
  assert.equal(seen.language, null);
  assert.equal(seen.dlcs, null);
});
