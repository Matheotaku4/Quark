# Contributing

## Build

```bash
cargo build --locked
cargo build --locked --manifest-path quark-tauri/Cargo.toml
```

On Debian/Ubuntu the Tauri crate needs `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
`librsvg2-dev`, `libayatana-appindicator3-dev`, `libudev-dev`, `libssl-dev`,
`libsodium-dev`, `cmake` and `pkg-config`.

## Checks

```bash
cargo fmt --all --check
cargo fmt --manifest-path quark-tauri/Cargo.toml --check
cargo clippy --all-targets --locked -- -D warnings
cargo clippy --manifest-path quark-tauri/Cargo.toml --all-targets --locked -- -D warnings
cargo test --locked
cargo test --manifest-path quark-tauri/Cargo.toml --locked
./tools/check-version.sh
for f in quark-tauri/ui/*.js; do node --check "$f"; done
node --test ui-tests/*.test.mjs

# Captures de référence de l'interface (Xvfb, xwd, Node)
cargo build --locked --manifest-path quark-tauri/Cargo.toml
./tools/ui-screenshots.sh --binary quark-tauri/target/debug/quark-tauri
```

CI runs the same commands on pushes and pull requests to `main` and
`release/**`.

### End-to-end GOG cloud test

The GOG cloud save test runs the real `gogdl` binary against a local fake GOG
server. It is skipped when `QUARK_TEST_GOGDL` is not set:

```bash
QUARK_TEST_GOGDL=/chemin/gogdl cargo test --locked gog_cloud
```

Take the binary from the latest
[gogdl-quarked release](https://github.com/Matheotaku4/gogdl-quarked/releases)
(`gogdl-quarked-linux-x86_64`) or build it locally with
`cargo build --release --locked` in a gogdl-quarked checkout. The test writes a
fake session and points `GOGDL_QUARKED_TEST_ENDPOINTS` (reserved for tests,
loopback HTTP only) at its fake server; it never uses a real GOG account.

## UI work

The interface is frozen to its established layout: a library list on the left and a
game page on the right. Changes are limited to settings pages unless the
maintainer approves otherwise. UI strings live in French in the source and are
translated with `crate::i18n::tr` for Rust or `t("…")` for the browser bundle.
Every new browser key must be added to French, English, Spanish, German,
Portuguese and Russian.

Reference captures of the key screens are listed in `ui-tests/ui-screens.txt`,
rendered by `quark-tauri/ui/ui-shot.js` (`--ui-shot <screen>`) and stored in
`ui-tests/reference/ui/`. `tools/ui-screenshots.sh` renders the demo library on
a virtual X display, captures each screen and compares it pixel by pixel; the
`visual` workflow runs the same check on every pull request.
`ui-tests/frozen-ui.test.mjs` also checks the list-left, game-page-right order,
the screen manifest and that every captured screen has a 1360x860 reference.
References are generated on the ubuntu-22.04 GitHub runners: run the `visual`
workflow manually with `update` checked, download the `ui-references` artifact
and commit the PNG files with the change. `./tools/ui-screenshots.sh --update`
also works locally, but another WebKit or font stack may exceed the comparison
tolerance.

## Release

```bash
./tools/bump-version.sh <version>
```

Update `docs/release-notes.md`, commit, wait for CI, then create and push the
`v<version>` tag. The release workflow builds only from that tag.

Release titles and release notes are written in English. The changelog and the
commit messages stay in French.

## Commit authorship

Only people author commits. The maintainer commits as
`Matheotaku4 <matheobeucler1@gmail.com>`; any other contributor commits under
their own name and email. Never credit an AI tool as author, co-author or
contributor: do not add AI `Co-Authored-By` or generated-by trailers.
