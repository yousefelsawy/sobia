# Larp More Better upstream snapshot

This directory contains a small snapshot of the pure Rust settings contract
from Larp More Better, with one documented metadata modification described
below. It is used by Sobia's adapter for LMB's document parser, registry
metadata, built-in preset definitions, and regression tests. No LMB runtime
code or binaries are vendored.

## Snapshot

- Upstream project: <https://github.com/larp-more-better/larp-more-better>
- Upstream tag: `v0.9.1`
- Upstream commit: `8e9044a022072158ce0f7ff0b7ecd2151727cf10`
- Source path: `launcher/crates/larp-settings-core/`
- License: GPL-3.0-or-later (see `LICENSE` in that crate and the repository root)
- Captured: 2026-12-27
- Local modifications: (1) one choice token in `registry.rs` that referred to
  a discontinued community launcher preset was removed from the accepted
  option list. Existing stored values are still treated as opaque strings,
  displayed with a generic fallback label rather than the retired name, and
  preserved when other settings change. (2) `src/pipeline.rs`,
  `src/presets.rs`, and `tests/contracts.rs` differ only in `rustfmt`
  formatting from the v0.9.1 snapshot. `Cargo.toml` is unchanged. This
  provenance note and the upstream license copy were added.

The crate is intentionally excluded from the root Cargo workspace so that
`cargo fmt`/`clippy` do not alter or lint third-party code. Sobia depends on it
by path and keeps our own contract tests beside our adapter.

## Why this is reused

LMB's settings document is not generic strict TOML. It has tolerant parsing,
value validation, preset ownership, and option metadata that drive what the
launcher may safely write. Reusing this pure, dependency-free crate avoids
silently drifting from those rules.

## Updating

1. Check the upstream release notes, license, and changes under
   `launcher/crates/larp-settings-core/`.
2. Replace this snapshot with the same directory from the target release.
3. Update the tag/commit above and review the diff for local modifications.
4. Run `cargo test --workspace` and follow the version procedure in
   `docs/lmb-compatibility.md`.
5. Keep attribution and the GPL license with the snapshot.
