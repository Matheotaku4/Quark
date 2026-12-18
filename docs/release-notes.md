# Quark 3.4.1 — Packaging, documentation and maintenance

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.4.1

Quark 3.4.1 keeps the 3.4.0 features and prepares the next packages.

- **Flatpak preparation:** the repository includes a source-based Flatpak
  recipe ready for Flathub, with AppStream metadata, five re-pinned English
  screenshots and a local and CI check script. Quark is not published on
  Flathub yet.
- **AUR preparation:** the repository includes a `quark-bin` AUR recipe,
  checksums tooling and installation notes. The package is not published on
  the AUR yet.
- **Documentation:** the README version history and the Flatpak guide are
  cleaned up. The README no longer repeats 3.3.2 items in the 3.4.0 section.
- **Translations:** unused interface keys are removed from the six language
  catalogues, and the **What's new** dialog now describes 3.4.1.
- **Quality:** reference screenshots now have an automated visual guard, the
  Rust code is split into modules by role with the same commands, and the idle
  memory budget test matches the CI baseline.

No user-facing behaviour change is expected in this maintenance release.
