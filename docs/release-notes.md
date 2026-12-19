# Quark 3.5.0 — Site search moved into the extension

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.5.0

Quark 3.5.0 moves all site search logic out of the launcher and into the search
extension. Quark now understands three generic declarative drivers (`json`,
`html` and `flow`) and no longer ships built-in site drivers. A site fix can
ship as a manifest update without a new Quark release.

- **Generic site drivers:** `json`, `html` and a declarative `flow` driver
  cover JSON APIs, HTML pages, WordPress REST APIs and multi-step sites. The
  official extension manifest is now version 2.0.0 and requires Quark 3.5.0.
- **More driver options:** 16 allowed browser headers, blocked-result filters,
  deduplication, byte-size parsing, relevance mode and aliases, accepted HTTP
  statuses and optional steps.
- **No site search without an extension:** Quark installs no search extension
  by default. Add an HTTPS manifest URL in **Settings → Extensions**; the same
  tab refreshes or removes it. Extensions that relied on the removed built-in
  site drivers must use the generic drivers.
- **Portable visual check:** reference screenshots are compared by 24 px block
  averages instead of exact pixels, so different WebKitGTK and font versions
  do not break the visual guard. Demo posters are drawn with the embedded
  Archivo font on a canvas for consistent rendering. Set
  `UI_SHOT_ENGINE=pixel` to use the old comparison.

## Under the hood

- **Modules split:** `src/mods.rs`, `src/game_search.rs` and the Tauri
  `providers`, `features` and `extras` modules are split into thematic
  submodules without changing public commands.
- **Documentation:** the README has a table of contents and old "What's new"
  sections were removed.
