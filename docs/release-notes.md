# Quark 3.5.1 — The prefix picker uses the executable dialog

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.5.1

Quark 3.5.1 aligns the Wine/Proton prefix picker with the executable picker.

- **Matching dialog:** the folder button next to **Prefix Path** in game
  settings now opens the same system dialog as the executable button. Cancel
  keeps the current value, and **Automatic** still clears the field.
- **Smaller dependencies:** the Tauri dialog plugin is no longer used. Folder
  and executable pickers share the same dialog library.

## Under the hood

- **Cleanup:** the `pick_prefix_folder` command and its capability are
  removed. The Flatpak Cargo sources are regenerated without
  `tauri-plugin-dialog`.
