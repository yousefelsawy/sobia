# Architecture

Status: Tauri shell, theme foundation, pure LMB adapter, settings studio, and
independent HDR controls are implemented. The official headless launch flow is
the next slice. This document is updated with every boundary change.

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

Frontend-only preferences (theme selection, window preferences, recent install
identities) are stored in the application's local preference storage, not in
`lmb.toml`. Secrets and absolute machine paths must not be placed in tracked
source.

### Desktop boundary (`src-tauri/`)

Tauri 2 hosts the UI in WebView2. The Rust layer exposes only explicit commands
for:

- selecting/discovering an LMB root;
- loading the settings snapshot;
- applying validated edits with a revision precondition;
- checking launch readiness and starting a launch;
- reading launch state and revealing an allowed log;
- saving UI preferences.

No generic command-execution, arbitrary URL, or whole-filesystem API is exposed.
The capability manifest is minimal. Remote content is not loaded; CSP is
restricted to the bundled application.

The commands currently exposed are `app_info`, `load_settings`,
`apply_settings`, and `reset_hdr_overrides`. Each settings command either takes
the exact typed snapshot from `sobia-lmb` or maps its structured error into a
stable `{ code, message }` object. The lock and backup directory are resolved
server-side; the webview never chooses a backup path.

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
   directory, flush/replace atomically, verify the result can be parsed, and
   keep a recovery snapshot in Sobia's app data.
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
avoids reproducing a moving target.

While LMB holds its start lock, settings are read-only in Sobia. When the launch
ends, Sobia reloads the file because LMB may have migrated or repaired it.
Launch failures present a plain explanation and the relevant LMB log path.

## Data ownership

| Data | Owner | Location |
|---|---|---|
| Game settings | LMB / user | `<LMB root>/lmb.toml` |
| Launch logs | LMB | `<LMB root>/logs` and root logs |
| Recovery copies | Sobia | Sobia application data (outside the LMB install) |
| Themes/window preferences | Sobia | Sobia application data |
| Source, docs, tests | Sobia | This repository |
| Session notes and local paths | maintainer only | ignored `docs/local/` |

## Future adapters

Other LARP-family launchers do not share one settings schema. A future adapter
implements the same trait boundary as LMB: discover, read, validate, write, and
launch. The UI must not branch on LMB filenames. A version without a tested
adapter is shown as unsupported/read-only.

## Non-goals

Sobia does not replace Native Setup, texture baking, compiler or dependency
installation, mod management, save editing, achievement tracking, shader cache
repair, or automatic LMB updates.
