# Quark 2.5.0 — reliable core and living library

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Move your library to a new machine

**Settings → Saves** now has **Export profile** and **Import profile**. A
`.quarkprofile` file keeps portable settings, saved views, launch profiles and
the personal side of every game: status, notes, favorites, tags, playtime and
sessions. Import shows a preview, lets you choose the categories and offers
merge or replace. Games are matched by store id first, then by Steam id, then by
name, so a new PC or Steam Deck finds them without the old paths. Missing paths
are listed so you can relink them.

No API key, token or machine path is written to the profile. In merge mode your
local notes and playtime stay, and tags are combined.

## Know when you are offline

A global **Offline** banner appears on a network failure. It explains that some
features are unavailable, offers **Retry** to reload every failed panel, and
clears itself when the connection returns. The local library and game launch
keep working.

## Copy a clear diagnostic report

**Settings → About** has a **Diagnostics** card. It shows the version, session,
GPU and driver, detected tools, Proton runtimes and provider status. You can
copy the report or save it as JSON. `quark --doctor --json` prints the same
report for scripts. Secrets are never included and personal paths are shortened
to `~`.

## Smaller fixes

- **Proton at startup** is now a setting in General. It stays on by default.
- **Closing Quark** with a game or an installer running asks first. Installers
  get five seconds to stop before `SIGKILL`.
- **Store installs** are refused before download when free disk space is too
  low.
- **Unicode titles** no longer break when an edition suffix is removed.
- **Translations** for es, de, pt and ru lose the last English leftovers.

## Quality

- MSRV is Rust 1.89 and has its own CI job.
- Nightly fuzzing covers the artwork, tar, ELF and zip-path parsers.
- `docs/unsafe-audit.md` lists every `unsafe` block with its invariant.
- A new integration test exports a profile to disk and imports it back.

## Checks

- `cargo test --locked`: 495 tests pass, 5 ignored.
- `node --test ui-tests/*.test.mjs`: 77 tests pass.
- `cargo fmt --check`, clippy `-D warnings` and `tools/check-version.sh` pass.
- The Tauri crate is compiled by CI with WebKitGTK.
