import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const ui = join(root, "quark-tauri", "ui");
const context = vm.createContext({ console });
vm.runInContext(readFileSync(join(ui, "html.js"), "utf8"), context, { filename: "html.js" });
const { paginate, visibleRange } = vm.runInContext("QuarkHTML", context);

test("la galerie découpe les captures en pages complètes", () => {
  const first = paginate(50, 24, 0);
  assert.equal(first.page, 0);
  assert.equal(first.pages, 3);
  assert.equal(first.start, 0);
  assert.equal(first.end, 24);
  const second = paginate(50, 24, 1);
  assert.equal(second.page, 1);
  assert.equal(second.start, 24);
  assert.equal(second.end, 48);
  const third = paginate(50, 24, 2);
  assert.equal(third.page, 2);
  assert.equal(third.start, 48);
  assert.equal(third.end, 50);
  assert.equal(paginate(0, 24, 0).pages, 1);
  assert.equal(paginate(50, 24, 9).page, 2);
});

test("la liste virtuelle ne rend que la fenêtre visible", () => {
  const count = 600, height = 54;
  const offsets = Array.from({ length: count + 1 }, (_, index) => index * height);
  const [start, end] = visibleRange(offsets, 0, 700, 3);
  assert.equal(start, 0);
  assert.ok(end >= 10 && end < 30, `fenêtre initiale : ${end}`);
  const [middle, middleEnd] = visibleRange(offsets, 54 * 300, 700, 3);
  assert.ok(middle > 280 && middle < 305, `début au milieu : ${middle}`);
  assert.ok(middleEnd > middle && middleEnd < 340, `fin au milieu : ${middleEnd}`);
  const [last, lastEnd] = visibleRange(offsets, count * height, 700, 3);
  assert.equal(lastEnd, count);
  assert.ok(last > count - 20);
});

test("la liste virtuelle démarre seulement au-delà de quelques centaines de jeux", () => {
  const source = readFileSync(join(ui, "library.js"), "utf8");
  assert.match(source, /const VIRTUAL_THRESHOLD = 300;/);
  assert.match(source, /QuarkHTML\.visibleRange/);
});
