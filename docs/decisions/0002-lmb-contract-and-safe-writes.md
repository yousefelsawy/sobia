# ADR 0002: Treat LMB's settings contract as external and versioned

- Status: accepted
- Date: 2026-12-27

## Context

`lmb.toml` is shared by LMB's launcher and in-game F10 settings. It contains
more than a simple strict TOML tree and its meaning changes with the LMB
version. Overwriting it with a generic settings object could drop unknown keys,
comments, raw overrides, or a concurrent change.

## Decision

Put all format knowledge in the pure `sobia-lmb` crate. Follow LMB 0.9.1's
document semantics, write via a same-directory temp file and atomic replace,
hold the launcher's `.launcher-start.lock`, require an unchanged revision, and
keep recovery snapshots outside the install. Unknown versions are read-only.

Where useful and license-compatible, follow or link upstream GPL settings code
at a pinned commit rather than duplicating nuanced rules from memory. Every
used portion is attributed. The 0.9.1 `larp-settings-core` snapshot is recorded
in `third_party/lmb/UPSTREAM.md`.

## Consequences

- More safety code than a simple TOML load/save, but failures are explicit and
  recoverable.
- Tests need fixture files covering tolerant syntax, unknown keys, and
  conflict/refusal paths.
- Only strict-TOML documents are writable in 0.1. Tolerant files are shown but
  kept read-only so a generic editor cannot silently normalize them.
- Supporting a future LMB version is a bounded adapter change with a documented
  evidence checklist.
