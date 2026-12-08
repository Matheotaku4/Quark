import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

const ui = new URL("../quark-tauri/ui/", import.meta.url);

test("l'interface ne référence plus les profils de lancement", () => {
  for (const file of readdirSync(ui).filter((f) => f.endsWith(".js") && f !== "hls.min.js")) {
    const source = readFileSync(new URL(file, ui), "utf8");
    assert.doesNotMatch(source, /profile_(save|delete|apply)|profilePickerModal|data-profile/);
  }
});
