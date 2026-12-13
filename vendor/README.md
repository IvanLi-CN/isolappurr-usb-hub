# Vendored dependencies

These crates are consumed through `[patch.crates-io]` in the root `Cargo.toml`.
The repository builds without crates.io access for them, and without depending
on a git remote staying reachable or a tag staying immutable.

| Directory | Source | Upstream state |
| --- | --- | --- |
| `gc9307-async/` | Published crate `gc9307-async` 0.1.1 | Released |

`husb311` is not vendored. It is published on crates.io and consumed as a
normal registry dependency; the driver lives in
`https://github.com/IvanLi-CN/husb311-rs`, which owns its tests and release
workflow.
