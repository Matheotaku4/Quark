# Quark 3.4.2 — AstralGames search fix

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.4.2

Quark 3.4.2 fixes AstralGames site search, which returned no result after the
site changed its search action.

- **Automatic search action discovery:** Quark reads the current Next.js action
  ID from the AstralGames JavaScript files, caches it, and retries once after a
  site deployment instead of depending on a fixed ID.
- **Browser-like requests:** AstralGames requests now send a browser
  User-Agent, Accept-Language, Origin and Referer headers, because the site is
  behind Cloudflare. The existing timeout and URL validation are unchanged.
- **Same result format:** AstralGames results keep their title, link, detail
  and cover fields.

No other user-facing behaviour changes in this release.
