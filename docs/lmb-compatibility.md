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

The Keyboard and mouse preset select exposes all of upstream LMB 0.9.1's real
choices: `default`, `classic`, `vodka`, and `custom`. Sobia previously omitted
the genuine `vodka` option by mistake; it is restored from the upstream
registry and round-trip tested. Stored values outside this option list are
still read, preserved, and shown generically in the Changed view rather than
being guessed or silently rewritten.

### Tree Tessellation guardrail

LMB 0.9.1's launcher warns when Tree Tessellation is enabled: it causes severe
GPU overhead on foliage and has been disabled by default since v0.7.0. Sobia
shows the same warning inline whenever `graphics.tree_tessellation` is true,
automatically opens that section in Essentials mode, and provides LMB's
**Disable Tree Tessellation** action. The action writes the ordinary boolean
change through the shared lock, backup and verification path, so the timed
Undo and Changed review remain available.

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

- **preset-owned quality values** compared with the built-in preset named as a
  reference (verified as active only when LMB's stamp matches);
- **personal/user values** compared with their documented defaults;
- **unrecognised mapped raw keys** shown read-only in Advanced with an unknown
  baseline, not claimed as factory defaults. Enumeration of every unknown
  nested table is still a known gap.

The Changed page names its baseline and shows the old/current value. Resetting
uses the same ownership rules as LMB, so a quality reset does not silently wipe
HDR, paths, or controls.

A `meta.launcher_preset` name alone is not treated as proof that a preset is
active. Sobia computes the v0.9.1 quality-settings fingerprint (console, quality
registry values with canonical defaults, and raw-block values) and compares it
with `meta.launcher_preset_settings`. If the stamp is missing or stale, the
preset remains a comparison reference only and the baseline is labelled
`unverified stamp`; it is not reported as the active preset. Legacy stamp
fingerprints from older LMB versions are not yet recognised, so those are also
shown conservatively as unverified.

### Profiles and portable files

The Profiles page lists LMB's five built-in presets from the vendored upstream
contract: PS5 Pro, Xbox Series X, Xbox Series S, Low-Spec 8 GB, and High-End
PC. Applying one uses the same quality ownership as LMB: it resets and stamps
the quality registry and the whole raw-block table owned by that preset
(including unrecognised raw keys, as upstream does), updates the console
target and records `meta.profile`, and leaves HDR targets, controls, paths,
and other personal settings alone. The shared lock, strict verification,
backup, atomic replace, and read-back policy remains in force. A stale or
missing quality stamp is shown as a modified profile rather than a verified
active profile.

**Export** writes LMB's portable, validated subset as a TOML profile file
through a native save dialog. **Import** reads a file up to 2 MiB through a
native open dialog, validates it with LMB's parser, previews the count of
portable settings, and asks before applying. Imports apply only portable
values present in the file; paths and unsupported fields are ignored. Because
LMB's portable allowlist includes some display/HDR, controls, and HUD fields,
an imported file can update those values too when they are present. Exports are
not a full `lmb.toml` backup. Sparse imports overlay only portable entries
present in the file: unmentioned raw keys and `meta.profile` are preserved.
Rust owns the native open/save dialogs and reads imported files bounded to
2 MiB; exports refuse the live `lmb.toml` destination and replace confirmed
files atomically. The synthetic browser preview displays Profiles read-only
and never fakes a verified mutation. Sobia does not keep a separate named
profile library on disk yet.

## HDR controls and boundaries

LMB's normal `HDR Paper White` setting couples the scene and HUD when changed
live. Sobia exposes scene paper-white, black-floor and peak-brightness
controls, but **no longer offers a HUD-brightness override**. User hardware
testing showed that writing `LARP_HDR_PAPER_WHITE` to lower the HUD target did
not reliably lower the measured HUD luminance, so Sobia removed that control
from its editor. An older stored override is left untouched in `lmb.toml`
until the user explicitly clears it from the HDR studio; Sobia no longer
writes this key for normal edits.

| Intent | Mapping | Notes |
|---|---|---|
| Scene paper white | `[overrides] LARP_HDR_GAME_NITS` | Scene output target; starting profile 203 nits. The same coupled key applies when no split exists; otherwise LMB's fallback is 203 |
| Black floor | `[overrides] LARP_HDR_FLARE`, falling back to `[graphics.game] hdr_black_floor` | 0–1 cleanup amount, not a full-range brightness or nits control |
| HDR peak brightness | `[display] hdr_peak_nits`, emitted as `LARP_HDR_PEAK_NITS` when nonzero | Highlight target up to 10,000 nits; 0 lets LMB use the display's report. Sobia shows this in the HDR studio and captures the primary display's Windows report only while Windows HDR is active |

LMB's startup resolution gives explicit environment overrides precedence over
the normal display setting. The normal live Paper White control in F10 can
still move both values during that session. Sobia validates retained scene and
floor overrides against the supported contract before writing. Legacy
`LARP_HDR_PAPER_WHITE` is recognized only for warning/cleanup, not presented as
a working brightness control. Third-party HDR layers such as NVIDIA RTX HDR
can overlap the game's HDR output. That is outside `lmb.toml`, but Sobia's
Display & HDR page offers a separate, consent-gated NVIDIA driver-profile
control that explains administrator rights and backs up original values.

A startup log check can report which values LMB recorded. It is evidence of
config propagation, not a measurement of photons emitted by the monitor.
Peak values are display/driver/Windows-Calibration dependent. DXGI's
maximum luminance can be a full-scale fill value rather than measured panel
capability, and is only meaningful as an HDR peak while Windows HDR is active.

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

LMB's runtime also owns Windows HDR auto-toggle. With LMB's HDR and Automatic
HDR detection settings enabled, it switches Windows HDR on for the game on the
selected monitor and restores it off when the game ends, only if that run
switched it on. Sobia's launcher does not toggle Windows HDR itself and does
not modify those LMB automation settings, so the official lifecycle remains in
place.

## Upstream references

- LMB source, tag `v0.9.1`:
  <https://github.com/larp-more-better/larp-more-better/tree/v0.9.1>
- Launcher behavior and CLI:
  <https://github.com/larp-more-better/larp-more-better/blob/v0.9.1/launcher/README.md>
- Upstream settings document:
  <https://github.com/larp-more-better/larp-more-better/blob/v0.9.1/crates/larp-hle/src/settings/lmb_config.rs>

Upstream facts here were checked against tag `v0.9.1` on 2026-12-27. If that
contract changes, this document and the adapter fixtures change in the same PR.
