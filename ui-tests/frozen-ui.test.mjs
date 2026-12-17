import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

const root = new URL("../", import.meta.url);
const html = readFileSync(new URL("quark-tauri/ui/index.html", root), "utf8");
const css = readFileSync(new URL("quark-tauri/ui/styles.css", root), "utf8");
const uiShot = readFileSync(new URL("quark-tauri/ui/ui-shot.js", root), "utf8");
const script = readFileSync(new URL("tools/ui-screenshots.sh", root), "utf8");
const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function screenNames() {
  const manifest = readFileSync(new URL("ui-tests/ui-screens.txt", root), "utf8");
  return manifest
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith("#"));
}

test("l'interface gelée garde la liste à gauche et la fiche à droite", () => {
  const side = html.indexOf('<aside class="side">');
  const list = html.indexOf('<div class="list" id="list"');
  const sheet = html.indexOf('<main class="sheet" id="sheet"');
  assert.ok(side > 0, "colonne de gauche absente de index.html");
  assert.ok(list > side && list < sheet, "la liste doit précéder la fiche");
  assert.ok(sheet > 0, "fiche du jeu absente de index.html");
  assert.ok(html.indexOf('<header id="top">') > 0, "barre du haut absente de index.html");
  assert.match(css, /\.main\{[^}]*display:grid[^}]*grid-template-columns:var\(--sidew\) 1fr/);
  assert.match(css, /body:not\(\[data-view=library\]\) \.side\{display:none\}/);
});

test("chaque écran figé possède sa capture de référence en 1360x860", () => {
  const screens = screenNames();
  assert.ok(screens.length >= 8, "au moins huit écrans figés attendus");
  assert.match(script, /screens_file="ui-tests\/ui-screens\.txt"/);
  const references = readdirSync(new URL("ui-tests/reference/ui/", root))
    .filter((name) => name.endsWith(".png"))
    .sort();
  assert.deepEqual(
    references,
    screens.map((name) => `${name}.png`).sort(),
    "les références doivent correspondre exactement à ui-tests/ui-screens.txt",
  );
  for (const name of screens) {
    const png = readFileSync(new URL(`ui-tests/reference/ui/${name}.png`, root));
    assert.ok(png.subarray(0, 8).equals(PNG_SIGNATURE), `${name}.png doit être un PNG`);
    assert.equal(png.readUInt32BE(16), 1360, `${name}.png : largeur attendue 1360`);
    assert.equal(png.readUInt32BE(20), 860, `${name}.png : hauteur attendue 860`);
  }
});

test("chaque écran figé a son scénario dans ui-shot.js", () => {
  assert.ok(html.indexOf('<script src="ui-shot.js"></script>') > 0, "ui-shot.js doit être chargé");
  assert.ok(
    html.indexOf('<script src="ui-shot.js"></script>') < html.indexOf('<script src="app.js"></script>'),
    "ui-shot.js doit précéder app.js",
  );
  for (const name of screenNames()) {
    assert.ok(uiShot.includes(`"${name}":`), `scénario absent de quark-tauri/ui/ui-shot.js : ${name}`);
  }
  assert.match(uiShot, /invoke\("ui_shot_ready"\)/);
});
