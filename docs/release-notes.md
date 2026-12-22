# Quark 3.6.3 — End-to-end GOG cloud test and settings screenshot

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.6.3

Quark 3.6.3 is a stabilisation release: no visible feature changes, with a new
end-to-end GOG cloud test, a new reference screenshot and safer test endpoints.

- **GOG cloud end-to-end test:** `tests/gog_cloud_e2e.rs` runs the real `gogdl`
  binary (gogdl-quarked 0.1.1) against a local fake GOG server and covers the
  first download, upload, conflict, download-only before launch, timeout and
  expired session scenarios. CI downloads the published binary, checks its
  SHA-256 and runs `QUARK_TEST_GOGDL=… cargo test --locked gog_cloud`.
- **Game settings screenshot:** `ui-tests/reference/ui/game-settings.png`
  (1360×860) captures the game settings dialog on the **Compatibility** tab
  (Proton, performance and tools). The screenshot suite now compares 12
  captures.
- **Safer test endpoints:** gogdl-quarked 0.1.1 limits
  `GOGDL_QUARKED_TEST_ENDPOINTS` to loopback HTTP (`127.0.0.1`, `localhost`,
  `[::1]`), refuses every other address with exit code 2 before reading a token
  or sending a request, and refuses redirects to non-local hosts.

The settings merges from 3.6.2 and the library controls from 3.6.1 are
unchanged. See `docs/verification/3.6.3/README.md` for the verification record.
