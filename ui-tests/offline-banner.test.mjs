import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const root = new URL("../", import.meta.url);
const html = readFileSync(new URL("quark-tauri/ui/index.html", root), "utf8");
const core = readFileSync(new URL("quark-tauri/ui/core.js", root), "utf8");
const styles = readFileSync(new URL("quark-tauri/ui/styles.css", root), "utf8");

test("le bandeau hors ligne existe et propose un réessai", () => {
  assert.match(html, /id="offline"/);
  assert.match(html, /data-offline-retry/);
  assert.match(core, /addEventListener\("offline"/);
  assert.match(core, /addEventListener\("online"/);
  assert.match(core, /isNetworkError/);
  assert.match(core, /retryNetwork/);
  assert.match(core, /renderAll\(\)/);
  assert.match(core, /clearCaches\(\)/);
});

test("le bandeau est mis en forme sans casser le thème", () => {
  assert.match(styles, /\.offline\{/);
  assert.match(styles, /\.offline-dot\{/);
  assert.match(styles, /--danger/);
});

test("les libellés hors ligne ont quatre traductions", () => {
  const context = vm.createContext({});
  vm.runInContext(
    readFileSync(new URL("quark-tauri/ui/i18n-l10n.js", root), "utf8"),
    context,
  );
  const l10n = vm.runInContext("L10N", context);
  for (const key of [
    "Offline",
    "Retry",
    "Back online.",
    "Some network features are unavailable.",
  ]) {
    assert.equal(l10n[key]?.length, 4, key);
    assert.ok(l10n[key].every((value) => value.trim()), key);
  }
});
