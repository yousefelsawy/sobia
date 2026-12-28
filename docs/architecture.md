# Architecture

Status: 0.1.0. Tauri shell, theme foundation, pure LMB adapter, settings
studio, independent HDR controls, official headless launch, RTX HDR control,
optional pinned DLC compatibility fix, memory saver and signed update manifest
verification are implemented. Final independent pre-release audits found no
P0/P1 issue; accepted limits are recorded in `docs/testing.md`. This document
is updated with every boundary change.

## Goal

Sobia is a polished, themeable desktop layer over an existing Larp More Better
(LMB) installation. It owns presentation, settings editing, and the user-facing
launch experience. LMB continues to own its runtime, installer, updates,
validation, and launch policy.

## Components

```text
┌───────────────────────────────┐
│ React + TypeScript UI         │
│ views, themes, local prefs    │
└──────────────┬────────────────┘
               │ typed Tauri commands
┌──────────────▼────────────────┐
│ src-tauri (shell boundary)    │
│ path selection, session state │
│ launch child + notifications  │
└──────────────┬────────────────┘
               │ pure Rust API
┌──────────────▼────────────────┐
│ crates/sobia-lmb              │
│ LMB adapter, document model   │
│ metadata, policy, launch plan │
└──────────────┬────────────────┘
               │ files + documented CLI
      ┌────────┴─────────┐
      │ selected LMB dir │
      │ lmb.toml         │
      │ larp-launcher.exe│
      └──────────────────┘
```

### UI (`src/`)

The React application receives typed snapshots from the backend. It never gets
arbitrary shell or filesystem APIs. All presentation metadata comes through the
same neutral model, so a future install format does not leak into components.

Frontend-only preferences (theme selection, reduced-motion choice, and the
last chosen install root) are stored in WebView local preference storage, not
in `lmb.toml`. Secrets and absolute machine paths must not be placed in tracked
source.

### Desktop boundary (`src-tauri/`)

Tauri 2 hosts the UI in WebView2. The Rust layer exposes only explicit commands
for:

- selecting/discovering an LMB root;
- loading the settings snapshot;
- applying validated edits with a revision precondition;
- checking launch readiness and starting a launch;
- reading launch state and a bounded excerpt from an allowed log;
- applying built-in or imported LMB profiles and exporting the current portable
  profile through native save/open dialogs;
- saving UI preferences.

No generic command-execution, arbitrary URL, or whole-filesystem API is exposed.
The capability manifest is minimal: core defaults, native dialog open for
folder/profile selection, and WebView zoom so the visible zoom controls work.
Remote content is not loaded; CSP is
restricted to the bundled application.

The commands currently exposed are `app_info`, `load_settings`,
`apply_settings`, `reset_hdr_overrides`, `start_launch`, `launch_status`,
`read_launch_log`, `detect_hdr_display`, `apply_builtin_profile`,
`apply_imported_profile`, `pick_profile_file`, `save_profile_export`,
`rtx_hdr_status`, `rtx_hdr_disable`, `rtx_hdr_restore`,
`rtx_hdr_disable_elevated`, `rtx_hdr_restore_elevated`, `check_for_update`,
`download_update`, `install_update`, `dlc_fix_status`,
`dlc_fix_download_and_enable`, and `dlc_fix_disable`. The RTX commands derive the one
supported `larp.exe` path from the validated install root; update commands
accept only a signed `UpdateCandidate` and compute staging locations in Rust.
Folder selection and profile file selection use the dialog plugin directly.
The webview never supplies an export destination: Rust opens the save dialog
and writes only to the user's chosen path, never over the live `lmb.toml`
and through a temporary file plus atomic replace. Profile imports are read and
validated in Rust inside the same dialog command (bounded to 2 MiB), so no
arbitrary path-reading command is exposed; it is then applied with a
revision precondition. Each
settings command either takes the exact typed snapshot from `sobia-lmb` or maps
its structured error into a stable `{ code, message }` object. The lock and
backup directory are resolved server-side; the webview never chooses a backup
path. Process state lives in Tauri-managed Rust state rather than the webview.

### LMB adapter (`crates/sobia-lmb/`)

This pure library has no Tauri or UI dependency. It owns:

- installation discovery and version detection;
- a document representation that preserves comments, ordering, and unknown
  keys;
- metadata/descriptions for the supported settings, grouped into pages;
- default/preset baseline comparison;
- validation and semantic mapping (including independent HDR values);
- lock, revision, backup, and atomic-write policy;
- argv/environment planning and launch-readiness checks.

The adapter speaks only to files and the documented LMB headless launch path.
It never edits runtime binaries.

## Settings data flow

1. **Open** — validate the selected directory, identify the LMB version, read
   `lmb.toml`, compute its content revision, and build a view model.
2. **Edit** — send a typed change set plus the revision the UI started from.
   The backend reloads and refuses if the file changed or another writer owns
   the lock.
3. **Persist** — hold the shared lock, write to a temp file in the same
   directory, flush/replace atomically, read back and compare the exact bytes
   and hash, restore the original if that verification fails (including a read
   error), and keep a recovery snapshot in Sobia's app data. If restoration
   itself fails, the error names both failures and the backup location.
4. **Refresh** — return a fresh view model and revision. Nothing in the UI
   assumes a write succeeded until this response arrives.

The document parser/writer is deliberately not a generic TOML round-tripper.
LMB accepts a tolerant subset (for example Windows paths and case-insensitive
tokens), so Sobia uses the upstream-compatible settings contract or a
contract-tested compatibility layer. Unsupported syntax is surfaced, never
silently rewritten.

Current implementation:

- `load_snapshot` computes a SHA-256 revision and builds a neutral, serializable
  view model from LMB's registry metadata.
- `apply_changes` requires the caller's revision to match, takes the shared OS
  lock, validates every change against a typed domain, edits a format-preserving
  document, validates the result, writes a backup outside the install, replaces
  the file atomically, verifies the bytes, and returns a fresh snapshot.
- `reset_hdr_overrides` removes only the three Sobia-managed startup keys.
- `apply_builtin_profile` copies upstream preset ownership (quality registry
  and raw-block values), updates `meta.console`, writes LMB's quality stamp,
  and commits through the same lock/backup/atomic/read-back path. Imported
  profiles overlay their validated portable entries only, preserve
  `meta.profile`, and never remove unowned personal fields. Built-in raw-table
  ownership includes unknown keys, matching upstream. `export_profile` uses
  upstream's portable allowlist
  and strips machine paths; it is neither a full-file backup nor a separate
  named profile library.
- HDR fallback reporting follows LMB 0.9.1: HUD defaults to 150 nits and scene
  to 203 when `display.hdr_paper_white` is absent; when that coupled key is in
  range it supplies both. Black floor reads `[graphics.game] hdr_black_floor`.
  Managed override names are matched case-insensitively and folded to their
  canonical uppercase spelling on write or reset.
- Invalid, duplicate, unknown, stale, locked, unsupported, or non-round-trippable
  requests stop before any write.

## Change and baseline model

LMB's effective baseline is contextual. Sobia makes that explicit:

- **Preset baseline** — values owned by the selected built-in LMB preset.
- **Factory baseline** — documented engine/launcher fallback values for
  personal settings.
- **Current** — what is actually in `lmb.toml`, including explicit values equal
  to defaults and unknown entries.

The Changed view shows only real leaf differences and always displays which
baseline it is comparing against. Keys Sobia has no metadata for remain visible
under Advanced and still participate in change detection.

## Launch flow

Normal launch uses LMB's own `larp-launcher.exe --play` entry point with its
working directory set to the selected install. Sobia starts that process
without showing the native launcher UI, then observes and surfaces its exit.
This preserves LMB's release verification, recovery, and launch policy, and
avoids reproducing a moving target. The native review tracks one managed
launch, passes only `--play`, sets console stdio to null, uses Windows
`CREATE_NO_WINDOW`, and waits on a background thread. The waiter is created
before the child so a thread-creation failure cannot orphan a launcher. Starting
is refused unless the folder matches Sobia's compatibility contract.

While LMB holds its start lock, settings are read-only in Sobia. When the launch
ends normally or with an error, Sobia reloads the file because LMB may have
migrated or repaired it. Launch failures present a plain explanation and, on
request, a local excerpt (at most 12,000 characters) from the newest existing
file among `logs/play.log.err`, `logs/play.log`, `logs/launcher.log`, and
`larp-startup.log`. Nothing is uploaded.

Current implementation:

- `sobia_lmb::launch_plan` and `inspect_install` gate and describe the process.
- `launch::start` manages a single running launch, records exit code or an
  actionable failure, and coordinates a waiter created before the process.
- the React launcher polls status, marks editing unavailable as soon as a
  launch begins, keeps polling after lock appearance, and refreshes the
  snapshot when the process ends. On boot it asks the backend for existing
  launch state, so reloading the renderer re-attaches instead of unlocking
  editing. A failed status read is not treated as process exit: editing stays
  locked and polling retries. The backend also refuses settings writes while a
  managed launch runs.
- the native main window sets `browserAcceleratorKeys` to false, keeping
  WebView reload and DevTools shortcuts out of the app's normal keyboard
  surface. Release verification must still exercise the packaged window.
- log reading is restricted to the known relative names, bounded to a tail of
  24,000 bytes and 12,000 output characters, and never exposes arbitrary files.
  Candidate paths reject symlink/reparse components, traversal, and targets
  outside the selected root. The tail is read through a bounded `take` on one
  open handle, so a file growing after its metadata read cannot exceed the
  window. The bounded tail may drop or retain a partial edge line, and a file
  growing by more than the window mid-read can make the returned bytes lag the
  newest EOF until a later request.
- LMB's runtime owns Windows HDR automation using its `display.hdr`,
  `display.hdr_auto`, and monitor selection settings: when it switches HDR on
  for the game it switches it off at exit. Sobia's shell does not toggle
  Windows HDR, preserving that lifecycle by starting only the official LMB
  launcher.

### Optional memory saver

`sobia.closeOnLaunch.v1` is a local WebView preference, not an LMB setting.
It is on by default. After a launch is confirmed `running`, the UI waits a
1.6-second grace period while normal polling continues; an immediate failure or
exit cancels the timer. It then calls `close_while_playing`; the Rust command
re-checks the live manager status, refuses if LMB is no longer running, and
closes only the Sobia window. LMB is an independent null-stdio child process
and continues normally. Reopening Sobia loads the saved folder and settings
from disk. With the preference off, Sobia remains open for live status, log
excerpts and automatic reloads. No background Sobia supervisor is left behind.

## Display peak detection

`display::primary_hdr_peak` queries DXGI for the active output at desktop origin
(the main display). While Windows HDR is active it reports the output's maximum
luminance and full-frame luminance. While Windows HDR is off, the same DXGI
fields describe the SDR desktop, not the display's HDR capability; Sobia
therefore reports no peak and never overwrites the saved value from that
reading. This is a target/hint, not a colorimeter measurement.

The HDR studio exposes LMB's `display.hdr_peak_nits` as a lane alongside scene
paper white and black floor. It
issues one automatic read when a session becomes ready, shows the result in
the lane, and applies the captured nits with Undo only when a reliable
HDR-active peak is available. Users can request another read with **Refresh
from display**.

## NVIDIA RTX HDR profile control

`rtx_hdr.rs` exists because NVIDIA RTX HDR is a driver-level HDR pass that can
overlap the game's own HDR output. It dynamically loads NVAPI, resolves the
game's per-game driver profile, and reads only the RTX HDR enable and driver
flag DWORDs the profile itself owns. It is not part of the LMB adapter and
does not read or write `lmb.toml`.

The Display & HDR card shows the driver-reporting state. Disable requires an
explicit confirmation explaining administrator rights. The backend first
backs up the original values under Sobia application data, then attempts the
write; when Windows elevation is needed the Tauri layer starts a narrowly
generated PowerShell helper using the validated game executable and backup.
The UI reports success only after a fresh driver read. Restore checks that the
backup belongs to the same executable and profile and consumes it only after
verified success.

## Signed launcher updates

`updater.rs` is self-contained and has no LMB argument. `check_latest` reads
GitHub Releases metadata for the public Sobia repository once a signing key is
configured, then verifies `latest.json` with an embedded Ed25519 public key.
`download_and_verify` stages the installer under Sobia local application data
after checking its signed size and SHA-256. `install_update` launches that
staged installer only after a separate confirmation in the UI.

Sobia and LMB have independent version contracts. Updating or reinstalling
Sobia does not discover, update, migrate, or rewrite LMB. After the installer
replaces the launcher, the existing `inspect_install` compatibility check
remains authoritative: a newer Sobia presented with an older or unknown LMB
version keeps that installation read-only. The private offline signing key is
kept outside tracked files.

## Optional community DLC fix

LMB 0.9.x can hide previously owned Ultimate Edition Upgrade and Vice City Pack
content by launching with `LARP_OWNED=none`. The repository
`nevardasilva/lmb-truekeys-bridge` publishes a community `larp_runtime.dll` and
documents pointing LMB at it through `[overrides] LARP_RUNTIME_DLL`. Sobia
integrates only that DLC fix, not the repository's TrueKeys bridge.

`dlc_fix.rs` downloads the pinned `larp_runtime.zip` from the upstream GitHub
release after explicit confirmation, checks the pinned archive SHA-256, parses
the ZIP in Rust, and extracts only `larp_runtime.dll` after CRC, size and
pinned DLL SHA-256 checks. The binary is stored in Sobia's app-data folder and
is never bundled with Sobia or executed during install. `apply_runtime_dll_override`
in the adapter is a dedicated transaction for that one override key: absolute
DLL path validation, canonical uppercase key, lossless TOML preservation,
start-lock, backup, expected revision, atomic replacement and read-back. A
foreign `LARP_RUNTIME_DLL` value is reported and never overwritten or removed.

## Data ownership

| Data | Owner | Location |
|---|---|---|
| Game settings | LMB / user | `<LMB root>/lmb.toml` |
| Launch logs | LMB | `<LMB root>/logs` and root logs |
| Recovery copies | Sobia | Sobia application data directory (outside the LMB install) |
| RTX HDR backup/staged installer | Sobia | Sobia local application data directory |
| Optional DLC-fix DLL | Upstream authors; local copy in Sobia app data | Sobia local application data directory |
| Themes/motion preference/recent root | Sobia | WebView local preference storage |
| Source, docs, tests | Sobia | This repository |
| Session notes and local paths | maintainer only | ignored `docs/local/` |

## Future adapters

Other LARP-family launchers do not share one settings schema, and the current
code is a **dedicated LMB adapter boundary, not a finished multi-launcher
plugin architecture**. `crates/sobia-lmb` is a pure Rust crate that owns
discovery, version gating, lossless reads/writes, profiling and launch plans;
the Tauri layer calls those functions rather than manipulating TOML itself.
The generic snapshot/setting model covers most of the studio UI, which makes a
second adapter feasible. There is not yet a Rust trait or dynamic registry
behind it, however.

To migrate to another launcher: implement and test a new pure adapter crate
for its file format, capabilities, version contract, launch plan and writes;
introduce a trait/enum boundary in the Tauri command layer; and add a neutral
settings page schema. The shell, zoom, themes, accessibility, update signer,
settings transaction presentation and generic Changed/Profiles views can be
reused. LMB-specific pieces to redesign or gate are the HDR studio and override
semantics, NVIDIA per-game RTX HDR/DLC-fix cards, LMB preset exports, title and
copy, and the official `larp-launcher --play` verification. Do not present
another launcher as supported until its real write/launch contract has its own
fixtures and review.

To update for a newer LMB: treat it as a new adapter version, not a settings
refresh. Refresh the vendored registry metadata, review changed defaults and
removed/renamed keys, update the strict version contract and translation
filters, re-check HDR override/write semantics against upstream, remove
retired compatibility workarounds when upstream fixes them, update DLC-fix
pinning only after reviewing its upstream compatibility, then run fixtures and
real-hardware smoke checks. Until that work lands, Sobia leaves unknown LMB
versions read-only rather than risking a lossy write.

## Non-goals

Sobia does not replace Native Setup, texture baking, compiler or dependency
installation, mod management, save editing, achievement tracking, shader cache
repair, or automatic LMB updates.
