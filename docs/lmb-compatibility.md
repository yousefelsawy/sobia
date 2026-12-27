# LMB compatibility contract

## Support policy

**First supported installation: LMB 0.9.1 on Windows x64.**

The backend probes the selected install and reports a status:

- **Supported** — known layout and settings contract; editing enabled.
- **Read-only / review needed** — recognizable LMB install but an untested
  version or contract; browsing is safe, edits are refused.
- **Not an LMB install** — missing required layout; no files are written.

Never infer support from a path name alone. The installed manifest, executable
layout, and settings file all contribute to the report. Support claims are
backed by fixture and live verification recorded in the repo.

## Files used

An LMB 0.9.1 root contains the launcher, manifest, and runtime. Sobia relies on:

- `lmb.toml` — shared settings document at the LMB root;
- `larp-launcher.exe` — official headless `--play` entry point;
- `release-manifest.json` / installed metadata — version and installation
  identity where available;
- LMB's own logs for launch error details.

Sobia does not depend on runtime binaries being a particular size or hash for
settings editing. It never modifies them.

## Why `lmb.toml` is not "just TOML"

Upstream documents its parser/writer as a lossless, ordered serializer for a
TOML subset. It intentionally accepts some syntax from hand-edited files (BOM,
`#` and `;` comments, unquoted tokens, flexible boolean spellings, and
Windows-style paths) that a strict generic TOML serializer may reject or
rewrite. It preserves unknown sections and keys through edits.

Sobia's adapter therefore follows the upstream settings contract for supported
versions. A normal edit must not drop unknown keys, normalize unrelated values,
convert line endings across the whole file, or erase user comments.

### Editing boundary in 0.1

Sobia edits files that parse as strict TOML, using a format-preserving document
editor. Comments, inline comments, ordering, unknown keys, a UTF-8 BOM, and
CRLF/LF line endings survive a supported edit. Sobia then re-parses the result
with both the strict editor and LMB's parser before replacing the file.

A file that only LMB's tolerant subset accepts — for example unquoted tokens,
semicolon comments, or unescaped Windows paths in basic strings — is displayed
using LMB's parser but marked **read-only** in Sobia. The same applies when
LMB's parser reports an issue a strict editor would rewrite. This is deliberate:
Sobia will not claim to preserve formatting it cannot safely round-trip.

Key sections observed in 0.9.1 include `meta`, `display`, `graphics`,
`controls`, nested control bindings, `ui`, `raw_block`, and `overrides`.
`[overrides]` carries raw startup environment overrides, so it is not a dumping
ground for arbitrary values.

### Controls metadata note

One historical community control-preset choice is intentionally omitted from
Sobia's public metadata and selectable options. An existing file containing
that stored value is still read, preserved, and reported in the Changed view;
Sobia labels any stored value outside its option list generically rather than
echoing it. Choosing a different supported preset replaces it normally.

## Version fallback

If a newer LMB changes its manifest, settings metadata, or semantics, Sobia
opens in read-only mode. Adding support means:

1. Read the upstream diff and update the adapter contract notes.
2. Add a synthetic fixture reproducing the new layout and edge cases.
3. Add or adjust metadata and rejection tests.
4. Validate a real launch/edit on a backed-up test installation.
5. Record the evidence and bump the support claim.

No UI component contains version-specific field names.

## Baselines and changed detection

LMB's defaults are not one static table. Console profiles and quality presets
own different sets of values, and personal settings such as HDR/UI preferences
are independent of quality resets.

For the supported contract Sobia separates:

- **preset-owned quality values** compared with the selected built-in preset;
- **personal/user values** compared with their documented defaults;
- **unrecognised raw keys** shown in Advanced and compared with the snapshot from
  which they were first observed, clearly labelled as such rather than claimed
  as factory defaults.

The Changed page names its baseline and shows the old/current value. Resetting
uses the same ownership rules as LMB, so a quality reset does not silently wipe
HDR, paths, or controls.

## HDR: the important split

LMB's normal `HDR Paper White` setting couples the scene and HUD when changed
live. For supported versions, Sobia exposes the distinct startup controls
instead:

| Intent | Mapping | Notes |
|---|---|---|
| HUD paper white | `[overrides] LARP_HDR_PAPER_WHITE` | HUD-only at startup; target in this project is 120 nits |
| Scene paper white | `[overrides] LARP_HDR_GAME_NITS` | Scene output target; user wants current 203-nit paper white kept |
| Black floor | LMB's black-floor/cleanup setting; default 0 | Near-black cleanup, not a full-range brightness control |

LMB's startup resolution gives explicit environment overrides precedence over
the normal display setting. The normal live Paper White control in F10 can
still move both values during that session. Sobia keeps the explicit startup
split and warns the user; the next launch reapplies the chosen startup values.

The UI must not call the coupled Paper White value "HUD brightness". It must
not change scene paper white or the black floor when only HUD brightness is
edited. Values are validated against the supported contract before writing.

A startup log check can report which values LMB recorded. It is evidence of
config propagation, not a measurement of photons emitted by the monitor.

## Launch contract

`larp-launcher.exe --play`, run with the LMB root as the working directory:

1. validates the release and title;
2. runs conflict/health checks;
3. recovers pending settings transactions;
4. takes its start lock;
5. starts the runtime and waits, returning the game's exit code.

Sobia invokes this without exposing the old window, then reports failure text
and the relevant log. Direct `larp.exe` launching is not the default because it
would bypass those responsibilities.

## Upstream references

- LMB source, tag `v0.9.1`:
  <https://github.com/larp-more-better/larp-more-better/tree/v0.9.1>
- Launcher behavior and CLI:
  <https://github.com/larp-more-better/larp-more-better/blob/v0.9.1/launcher/README.md>
- Upstream settings document:
  <https://github.com/larp-more-better/larp-more-better/blob/v0.9.1/crates/larp-hle/src/settings/lmb_config.rs>

Upstream facts here were checked against tag `v0.9.1` on 2026-12-27. If that
contract changes, this document and the adapter fixtures change in the same PR.
