import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("la fiche de vérification 3.6.3 reste publiée", () => {
  const record = read("docs/verification/3.6.3/README.md");
  assert.match(record, /Quark 3\.6\.3/);
  assert.match(record, /gogdl-quarked 0\.1\.1/);
});
