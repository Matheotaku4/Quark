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
```

CI runs the same commands on pushes and pull requests to `main` and
`release/**`.

## UI work

The interface is frozen to its established layout: a library list on the left and a
game page on the right. Changes are limited to settings pages unless the
maintainer approves otherwise. UI strings live in French in the source and are
translated with `crate::i18n::tr` for Rust or `t("…")` for the browser bundle.
Every new browser key must be added to French, English, Spanish, German,
Portuguese and Russian.

## Release

```bash
./tools/bump-version.sh <version>
```

Update `docs/release-notes.md`, commit, wait for CI, then create and push the
`v<version>` tag. The release workflow builds only from that tag.

Release titles and release notes are written in English. The changelog and the
commit messages stay in French.
