import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("la version 3.7.3 est alignée dans les manifestes, la documentation et les thèmes", () => {
  for (const path of ["Cargo.toml", "quark-tauri/Cargo.toml"]) {
    assert.match(read(path), /^version = "3\.7\.3"$/m, path);
  }
  assert.match(read("quark-tauri/tauri.conf.json"), /"version": "3\.7\.3"/);
  assert.match(read("README.md"), /\*\*Version 3\.7\.3\*\*/);
  assert.match(read("README.md"), /What's new in 3\.7\.3/);
  assert.match(read("CHANGELOG.md"), /^## \[3\.7\.3\] - 2026-12-24$/m);
  assert.match(read("docs/release-notes.md"), /^# Quark 3\.7\.3/m);
  assert.match(read("wiki/Home.md"), /What's new in 3\.7\.3/);
  const meta = read("flatpak/io.github.matheotaku4.quark.metainfo.xml");
  assert.match(meta, /<release version="3\.7\.3" date="2026-12-24">/);
  assert.match(meta, /releases\/tag\/v3\.7\.3/);
  assert.match(meta, /<release version="3\.7\.2" date="2026-12-23">/);
  assert.ok(existsSync(new URL("../docs/verification/3.7.3/README.md", import.meta.url)));
});

test("la MSRV réelle et les contrôles communs sont déclarés dans la CI", () => {
  assert.match(read("Cargo.toml"), /^rust-version = "1\.89"$/m);
  assert.match(read("quark-tauri/Cargo.toml"), /^rust-version = "1\.90"$/m);
  const rust = read(".github/workflows/rust.yml");
  const release = read(".github/workflows/release.yml");
  assert.match(rust, /dtolnay\/rust-toolchain@1\.89\.0/);
  assert.match(rust, /dtolnay\/rust-toolchain@1\.90\.0/);
  assert.match(rust, /--manifest-path quark-tauri\/Cargo\.toml/);
  assert.match(rust, /\.\/tools\/ci-rust-checks\.sh/);
  assert.match(release, /\.\/tools\/ci-rust-checks\.sh/);
  const script = read("tools/ci-rust-checks.sh");
  assert.match(script, /cargo clippy --all-targets --all-features --locked -- -D warnings/);
  assert.match(script, /cargo clippy --manifest-path quark-tauri\/Cargo\.toml --all-targets --locked -- -D warnings/);
  assert.match(script, /cargo test --locked/);
  assert.match(script, /cargo test --manifest-path quark-tauri\/Cargo\.toml --locked/);
  assert.match(script, /node --test ui-tests\/\*\.test\.mjs/);
});

test("le cache de l'interface est borné et le benchmark est reproductible", () => {
  const cache = read("quark-tauri/ui/cache.js");
  assert.match(cache, /const LIMIT = 32;/);
  assert.match(cache, /const TTL = 10 \* 60 \* 1000;/);
  assert.match(cache, /const keys = Object\.keys\(entries\);/);
  assert.match(cache, /delete entries\[key\];\n      entries\[key\] = entry;/);
  assert.match(cache, /global\.QuarkCache = \{ create, LIMIT, TTL \};/);
  const html = read("quark-tauri/ui/index.html");
  assert.ok(html.indexOf("cache.js") > 0 && html.indexOf("cache.js") < html.indexOf("core.js"));
  assert.match(read("src/artwork.rs"), /pub fn decode_bounded/);
  assert.match(read("quark-tauri/ui/saves.js"), /snap\.verified === false \? "disabled" : ""/);
  assert.ok(existsSync(new URL("../examples/bench_quark.rs", import.meta.url)));
  const verification = read("docs/verification/3.7.3/README.md");
  assert.match(verification, /RÉSOLU/);
  assert.match(verification, /BLOCKED|BLOQUÉ/);
  assert.match(verification, /À FAIRE/);
});
