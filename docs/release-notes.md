# Quark 2.5.2 — safer profile import and Epic launch fixes

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## An imported profile cannot run commands

A `.quarkprofile` received from someone else can no longer add a pre-launch
script or a wrapper. Quark also removes dangerous environment variables such as
`LD_PRELOAD`, `PATH`, `BASH_ENV`, `PYTHONPATH` and `NODE_OPTIONS` during import.
Your local values stay in place for those fields.

The import dialog now reports how many launch settings were ignored. Export is
unchanged: your own profile still keeps your scripts and wrappers, and only the
import is filtered.

## The pre-launch script has a deadline

The pre-launch script runs in its own process group with a 15-second limit. When
it runs longer, Quark stops the whole group with `SIGTERM`, then `SIGKILL`, and
starts the game anyway. Standard output and standard error are limited and
copied to `session.log`, so a script cannot block a launch or fill the log.

## Epic games get their sign-in parameters

For an Epic installation, Quark asks Legendary for the ephemeral launch
parameters and passes them to the game. A game that needs an Epic account can
now sign in when it starts.

If Legendary fails, the game still starts without the parameters and
`session.log` explains why. The ephemeral token is masked in every log line and
error message.

## `quark launch` follows the window

The command-line launch now uses the same path as the interface: Epic prefix
initialization, cloud save download before launch, Ludusavi wrap, pre-launch
script and Epic parameters. Both paths build the same command line.

## Clearer messages and safer images

- Without a managed Proton build, the error now says to open the Proton manager
  instead of mentioning Steam folders or `compatibilitytools.d`.
- A missing Ludusavi `manifest.yaml` is reported once, so a known game that is
  not backed up no longer fails silently.
- Custom artwork addresses must be public HTTPS URLs. `http://`, localhost and
  private addresses are refused.

## Smaller translation catalogs

Unused keys are removed from the six embedded Rust catalogs. A test checks that
every translated literal exists in all six files and that no catalog key is
dead.

## Checks

- `cargo test --locked` covers profile import filtering, the pre-launch timeout
  and output, Epic parameters and token masking, the missing Ludusavi manifest,
  artwork URL checks and catalog consistency.
- `node --test ui-tests/*.test.mjs` covers the six interface translations and
  the import hint.
- `cargo fmt --check`, clippy `-D warnings` and `tools/check-version.sh` pass.
- The Tauri crate is compiled by CI with WebKitGTK.
