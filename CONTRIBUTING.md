# Contributing to Quark

## Build

The native application lives in `quark-native/` and depends on the core crate
at the repository root through a path dependency.

```bash
cd quark-native
cargo build --release --locked
./target/release/quark-native --demo
```

Requirements: Rust 1.89 or newer, a C compiler (for `ring`) and a Wayland or
X11 session at runtime. No WebKitGTK, GTK, Node, Wayland or X11 development
headers are needed. Wayland keyboards use the system `libxkbcommon.so.0` at
runtime; without it Quark falls back to X11.

## Checks

```bash
./tools/ci-rust-checks.sh
./tools/check-version.sh
```

The script runs:

```bash
cargo fmt --all --check
cargo fmt --manifest-path quark-native/Cargo.toml --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo clippy --manifest-path quark-native/Cargo.toml --all-targets --locked -- -D warnings
cargo test --locked
cargo test --manifest-path quark-native/Cargo.toml --locked
```

CI runs the same checks on pushes and pull requests to `main` and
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

## Interface work

The native interface is drawn by `quark-native`: no UI toolkit, no HTML, no
webview. Views live in `quark-native/src/views/`, the immediate-mode toolkit in
`quark-native/src/ui.rs` and the renderer in `quark-native/src/gfx.rs`.

- Strings use `tr("key")` / `tf("key", args)` from `crate::i18n`. Every key must
  exist in all six catalogs: French, English, Spanish, German, Portuguese and
  Russian (`quark-native/assets/locales/*.json`, same key set everywhere,
  sorted keys, 2-space indent). The i18n tests check catalog load, catalog size
  and core keys; keep all six files aligned when you add or remove a string.
- Colors, radii and spacing come from `ui.theme` (`quark-native/src/theme.rs`),
  never from hard-coded values in views.
- Keep views free of blocking work: enqueue jobs through `App` / `backend.rs`
  and handle `BackendEvent`s in `App`.
- Update locale files in the same change as the code.

### Visual checks

Every screen can be rendered offscreen with the demo library, without an X
server:

```bash
cd quark-native
cargo build --release --locked
./target/release/quark-native --render edit /tmp/edit.png
./target/release/quark-native --render settings-stats /tmp/stats.png --width 1024 --height 680
QUARK_DEMO_LANG=en ./target/release/quark-native --render home /tmp/home-en.png
QUARK_DEMO_THEME=dracula ./target/release/quark-native --render library /tmp/library-dracula.png
```

`./tools/visual-captures.sh` renders the full set into `artifacts/ui-shots/`;
the `visual` workflow uploads the same captures as artifacts.
`./tools/readme-screenshots.sh` selects twelve of these views, re-encodes them
as 256-colour PNGs and writes the README gallery to `docs/screenshots/`. It downloads
the demo Steam artwork with `tools/fetch-demo-art.sh` into `artifacts/steam/`
(read by the app through `QUARK_DEMO_ART`) so the captures show real covers,
banners and logos. For interactions, run the app in a virtual X server
(`xvfb-run -s "-screen 0 1400x920x24"`) and use `xdotool`.

## Commit and release conventions

- Commit messages and CHANGELOG entries are written in French, release notes in
  English.
- `./tools/bump-version.sh <version>` updates `Cargo.toml`,
  `quark-native/Cargo.toml`, both lockfiles and the version strings in
  `README.md` and `site/index.html`. Update `docs/release-notes.md` as well.

## Commit authorship

Only people author commits. The maintainer commits as
`Matheotaku4 <matheobeucler1@gmail.com>`; any other contributor commits under
their own name and email. Never credit an AI tool as author, co-author or
contributor: do not add AI `Co-Authored-By` or generated-by trailers.
