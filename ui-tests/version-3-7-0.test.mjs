import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("la fiche de vérification 3.7.0 reste publiée", () => {
  const record = read("docs/verification/3.7.0/README.md");
  assert.match(record, /Quark 3\.7\.0/);
  assert.match(record, /v3\.7\.0/);
});
