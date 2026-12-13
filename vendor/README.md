# Vendored dependencies

These crates are consumed through `[patch.crates-io]` in the root `Cargo.toml`.
The repository builds without crates.io access for them, and without depending
on a git remote staying reachable or a tag staying immutable.

| Directory | Source | Upstream state |
| --- | --- | --- |
| `gc9307-async/` | Published crate `gc9307-async` 0.1.1 | Released |
| `husb311/` | `https://github.com/IvanLi-CN/husb311-rs` at `29f0fd9133c53c09c6e07645d374572b9e343f6b` | **Not published to crates.io** |

## `husb311`

The driver is vendored because it is not released. A `git` dependency would make
the firmware depend on GitHub reachability and on that commit staying reachable,
which is exactly the guarantee a published crate removes. Vendoring gives the
build the same reproducibility without requiring the publish step.

It is dual-licensed `MIT OR Apache-2.0`; both license texts are kept here.

**This copy is not a verbatim upstream snapshot.** These files carry local
fixes that upstream `29f0fd9` does not have, so copying the upstream tree over
this directory would silently revert them:

| File | Change | Why |
| --- | --- | --- |
| `src/driver.rs` | `init()` no longer writes the vendor-area `SoftReset` (`0xA0`); the write is now a separate opt-in `soft_reset()` | The published register table ends at `0x6F` and documents no reset register; the write made `init()` fail on a part that does not answer it |
| `src/driver.rs`, `src/types.rs` | Transmit-result classification keeps the latched TX bits separate and reports the strongest result | `TX_SUCCESS`, `TX_DISCARDED` and `TX_FAILED` are latched; treating them as one live state misreported delivered frames as failures |
| `src/registers.rs` | `Alert` bit values follow the datasheet (`1<<6` success, `1<<5` discard, `1<<4` fail) | The driver had these wrong, so every send was classified against the wrong bit |
| `tests/driver.rs` | Sync-mode expectations match the fixes above and the receive path's alert release | The suite still asserted the removed reset write, the inverted TX classification, and omitted the `Alert[2]` clear that unblocks the part |
| `Cargo.toml` | Empty `[workspace]` table | Without it the crate inherits this repository's workspace, and `cargo test` inside `vendor/` refuses to run |

When refreshing, re-apply these fixes (or upstream them first) and update this
table. Check with `rg -n 'must not depend on the vendor-area' vendor/husb311`.
Both API modes are gated: `just husb311-test` runs the sync and async suites.

To move to a published crate, do all of the following in one change:

1. Publish `husb311` to crates.io.
2. Replace the `[patch.crates-io]` entry with nothing and pin `husb311` in
   `[dependencies]` to the published version.
3. Delete `vendor/husb311/`.

Until then, refresh it by copying the upstream source tree (excluding build
output and repository scaffolding) and recording the new commit here.
