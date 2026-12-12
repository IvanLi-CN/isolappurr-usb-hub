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

To move to a published crate, do all of the following in one change:

1. Publish `husb311` to crates.io.
2. Replace the `[patch.crates-io]` entry with nothing and pin `husb311` in
   `[dependencies]` to the published version.
3. Delete `vendor/husb311/`.

Until then, refresh it by copying the upstream source tree (excluding build
output and repository scaffolding) and recording the new commit here.
