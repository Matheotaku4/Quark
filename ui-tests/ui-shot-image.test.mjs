import test from "node:test";
import assert from "node:assert/strict";
import { comparePng, crc32, decodePng, encodePng, parseXwd } from "../tools/ui-shot-image.mjs";

function xwdFixture(width, height, pixels) {
  const header = Buffer.alloc(100);
  const fields = [
    100, 7, 2, 24, width, height, 0, 0, 32, 0, 32, 32, width * 4, 4,
    0xff0000, 0x00ff00, 0x0000ff, 8, 256, 0, width, height, 0, 0, 0,
  ];
  fields.forEach((value, index) => header.writeUInt32BE(value, index * 4));
  const bytes = Buffer.alloc(width * height * 4);
  pixels.forEach(([r, g, b], index) => {
    bytes.writeUInt32LE((r << 16) | (g << 8) | b, index * 4);
  });
  return Buffer.concat([header, bytes]);
}

test("crc32 correspond à la valeur de contrôle connue", () => {
  assert.equal(crc32(Buffer.from("123456789")), 0xcbf43926);
});

test("PNG aller-retour conserve les pixels", () => {
  const rgb = Buffer.from([255, 0, 0, 0, 255, 0, 0, 0, 255, 10, 20, 30]);
  const decoded = decodePng(encodePng(2, 2, rgb));
  assert.equal(decoded.width, 2);
  assert.equal(decoded.height, 2);
  assert.deepEqual([...decoded.data], [...rgb]);
});

test("XWD est converti dans le bon ordre de couleurs", () => {
  const xwd = xwdFixture(2, 1, [[255, 0, 0], [0, 0, 255]]);
  const image = parseXwd(xwd);
  assert.equal(image.width, 2);
  assert.equal(image.height, 1);
  assert.deepEqual([...image.data], [255, 0, 0, 0, 0, 255]);
});

test("la comparaison signale les pixels différents et respecte les tolérances", () => {
  const reference = encodePng(2, 1, Buffer.from([10, 10, 10, 20, 20, 20]));
  const actual = encodePng(2, 1, Buffer.from([10, 10, 10, 30, 20, 20]));
  const strict = comparePng(reference, actual);
  assert.equal(strict.ok, false);
  assert.equal(strict.diffPixels, 1);
  assert.ok(strict.diff);
  const tolerant = comparePng(reference, actual, { channelTolerance: 12 });
  assert.equal(tolerant.ok, true);
  const allowed = comparePng(reference, actual, { maxDiff: 1 });
  assert.equal(allowed.ok, true);
  const identical = comparePng(reference, reference);
  assert.equal(identical.ok, true);
  assert.equal(identical.diffPixels, 0);
});
