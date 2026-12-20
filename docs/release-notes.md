# Quark 3.6.0 — Safer flows, per-site extension controls and library views

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.6.0

Quark 3.6.0 adds saved views, duplicate detection and per-site extension
controls, and hardens the declarative search flows.

- **Saved library views:** save the current search, filters, sort and grouping
  as a named view from the Filters menu, then apply or delete it.
- **Duplicate entries:** **Settings → Disk** lists entries that share an
  executable or a Steam AppID. Merging is always suggested, never automatic;
  it keeps one entry, carries over installations and data, and never deletes
  files.
- **Per-site extension controls:** disable one site without removing its
  extension. **Test** queries the site and shows a clear reason when it fails
  (DNS/TLS, HTTP, timeout, empty response or selector not found).
- **Local manifest import:** import an extension JSON file from disk (`file://`).
  Refreshing reads the file again and the same validation rules apply.

## Under the hood

- **Bounded flows:** each search is limited to 256 executed steps, 32 HTTP
  requests and 64 `foreach` items. The memory cache keeps at most 64 entries of
  4 KB each and is scoped per extension.
- **Clearer network errors:** requests distinguish timeout, connection failure
  (DNS or TLS), other errors and empty responses. HTTP handling is shared
  between the generic drivers and flows.
- **Smaller mods API:** only items used by the interface remain public in
  `src/mods/`.
- **Tests:** updated and new Rust and Node tests cover flow budgets, cache
  isolation, disabled sites, local import, duplicates, merging and saved views.
