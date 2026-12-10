# Quark 2.4.17 — Proton symlinks repaired

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Why Proton stopped

CachyOS and GE-Proton archives store most DLLs once in `files/lib/wine` and
replace the copy in `files/share/default_pfx/drive_c/windows/system32` with a
relative symlink. Older Quark versions skipped every symlink. The prefix then
had no `d3d8.dll` or `nvcuda.dll`, and Proton stopped with
`FileNotFoundError` before the game could start.

## What changed

Quark now extracts relative symlinks when their final target stays inside the
extraction folder. Absolute links and links that escape the folder are still
ignored. A regular file or folder from the archive can no longer follow a
symlink already present at its path.

Existing CachyOS and GE-Proton builds are repaired at startup: Quark recreates
the common missing links (`d3d8.dll`, `nvcuda.dll`, Internet Explorer and
ADO/OLE DB) from the build's Wine libraries, without a download. The Proton
manager also marks a build as **Incomplete installation** and offers
**Repair**. An older build stays marked **Update required** after this
targeted repair: the offline fix only covers the known links, while **Update**
downloads the full build again and restores the 1,589 or 1,610 links of the
default prefix.

## Bounded extraction

ZIP, TAR and TAR.XZ archives are limited to 32 GiB decompressed, 100,000
entries and an 8 GiB compressed file. The temporary TAR from a TAR.XZ archive
is also capped. A malicious archive can no longer extract without a limit.

## Checks

- Real GE-Proton11-17 and CachyOS 11.0 archives keep their 1,610 and 1,589
  symlinks. `d3d8.dll` and `nvcuda.dll` read from the prefix.
- `cargo test --lib`: 471 tests pass, 5 ignored.
- `node --test ui-tests/*.test.mjs`: 60 tests pass.
- `cargo fmt --check`, `node --check` and `tools/check-version.sh` pass.
