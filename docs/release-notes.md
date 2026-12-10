# Quark 2.4.16 — serialized Ludusavi configuration

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Ludusavi configuration locked

Since 2.4.15, `write_config` keeps the valid entries of the other games so
that two concurrent sessions keep their saves. One window remained: two games
started a few milliseconds apart could read the same old `config.yaml`,
compute their own list, then write one after the other. The last write erased
the other game's entry, and the first game's backup failed with
`No info for these games`.

`write_config` now holds a process-wide lock for its whole cycle: reading the
old file, keeping the entries, copying `config.yaml.bak`, writing and the
atomic rename. The lock is released before Ludusavi runs: `wrap` and `backup`
never hold it, and no function called under the lock takes it again. A lock
poisoned by a panic is recovered without propagating the panic.

The written content does not change: same order, same 200-entry cap, same
validation, same "write only if the content changes" rule.

## Checks

- `cargo test --locked`: 454 tests pass, 5 ignored.
- Test `des_lancements_simultanes_ne_perdent_aucune_entree`: 16 threads start
  together and keep their 16 entries. Twenty runs in a row pass; without the
  lock, all twenty fail.
- `cargo fmt --all -- --check` and
  `cargo clippy --all-targets --locked -- -D warnings` pass.
- `node --test ui-tests/*.test.mjs`: 56 tests pass.
- `tools/check-version.sh` confirms version 2.4.16 everywhere.
