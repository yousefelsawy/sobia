# ADR 0004: GPL-3.0-or-later and explicit credits

- Status: accepted
- Date: 2026-12-27

## Context

LMB is GPL-3.0-or-later. Sobia benefits from LMB's settings contract and may
reuse parts of its GPL-licensed settings code. The launcher must remain open
and redistributable for the community.

## Decision

License Sobia under GPL-3.0-or-later, retain applicable upstream notices when
code is reused, and credit LMB and all third-party dependencies in the tracked
documentation and notices. Do not ship proprietary dependencies or copy
third-party branding or assets.

## Consequences

- Sobia and distributed derivatives remain free/open source under the GPL.
- Every borrowed source file records provenance; dependency license review is
  part of release readiness.
- The project is independent and makes no endorsement claim.
