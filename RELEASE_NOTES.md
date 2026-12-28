# Sobia v0.1.0 — first public release

Sobia is a separate settings studio and launcher for **Larp More Better
(LMB) 0.9.1 on Windows x64**. It is an independent community project, not an
LMB fork and not affiliated with or endorsed by LMB, Rockstar Games, any game
publisher or any display manufacturer.

## Download and verify

- **Installer:** [Sobia_0.1.0_x64-setup.exe](https://github.com/yousefelsawy/sobia/releases/download/v0.1.0/Sobia_0.1.0_x64-setup.exe)
  - 3,169,011 bytes
  - SHA-256 `503234e42d5036195befdd0a62baee023d283c6cc8f28e4243e1fe4697bc44b2`
- **[latest.json](https://github.com/yousefelsawy/sobia/releases/download/v0.1.0/latest.json):** the Ed25519-signed update manifest embedded-key-verified by Sobia.
  This is **not** a Windows Authenticode signature. The installer is unsigned,
  so SmartScreen may warn. Compare the installer SHA-256 above before running it.
- Source is available under GPL-3.0-or-later. `LICENSE`, `CREDITS.md` and
  `THIRD_PARTY_NOTICES.txt` are also staged with the installed application.

## Included

- Near-black and purple visual studio with five themes, a customizer with
  contrast checks, readable scale, zoom and reduced-motion preferences.
- Safe lossless edits to `lmb.toml` with comments/ordering/unknown data
  preserved, changed-setting comparison, undo, backups, stale-revision refusal
  and running-game guards.
- Profiles, search, HDR controls (scene paper white, black floor, peak target),
  automatic primary-display peak detection and legacy HUD override cleanup.
- Official `larp-launcher.exe --play` launch flow, status/log reporting and the
  optional **Close Sobia while you play** memory saver (on by default).
- Optional RTX HDR per-game profile control with original-values backup and
  restore. Restore removes only validated settings in the game profile.
- Optional **DLC fix** setup: downloads only the pinned upstream
  `larp_runtime.zip` from `nevardasilva/lmb-truekeys-bridge` after confirmation,
  verifies pinned hashes, stores the DLL in Sobia app data and writes only
  `[overrides] LARP_RUNTIME_DLL`. The DLL is unsigned third-party GPL software;
  Sobia does not bundle or execute it and does not install the TrueKeys bridge.
- Signed update manifest checking. Sobia never installs a downloaded update
  without a separate confirmation.
- GPL-3.0-or-later licensing, upstream credits and bundled dependency notices.

## Verification and limits

Automated gates: 60 Vitest tests, 5 Playwright browser checks, 92 Rust tests
(two ignored live-network tests separately exercised against the pinned DLC
asset), Clippy with warnings denied, formatting, notices freshness and CI.
Final independent security, frontend and release audits found no P0/P1 issues;
ordinary-priority findings were fixed or accepted as documented.

The operator tested the memory saver against the real LMB install: Sobia
closed when the game opened and LMB continued. Real limits and environment
checks are recorded in [docs/testing.md](docs/testing.md).

## Not included in 0.1.0

- No Authenticode signing certificate or macOS/Linux build.
- No `hdr-larp`/ReShade add-on installation. Upstream now lists some LMB
  versions, but LMB 0.9.1 compatibility was not independently established.
- No game files, LMB runtime/mod binaries, ReShade or third-party DLLs are
  redistributed in the installer.

Licensed under GPL-3.0-or-later. Copyright 2026 Sobia contributors.
