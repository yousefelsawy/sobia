# Sobia

**A calmer, themeable settings studio and launcher for
[Larp More Better](https://github.com/larp-more-better/larp-more-better).**

Sobia is an independent desktop layer for an existing LMB installation. It
edits the settings you already share with LMB, explains what they do, shows
what differs from the selected baseline, and launches the game through LMB's
own official headless path. It is not an LMB fork and does not ship a game,
runtime, mods, or third-party brand assets.

> **Status:** Sobia 0.1.0, the first public release, built with Tauri 2, React,
> TypeScript, and Rust. The tested contract is **LMB 0.9.1 on Windows x64**.
> Download the Windows installer from the [v0.1.0 release](https://github.com/yousefelsawy/sobia/releases/tag/v0.1.0).
> The update manifest is Ed25519-signed; the installer itself is **not
> Authenticode code-signed**, so Windows SmartScreen may warn. Release
> artifacts and checksums are listed in [RELEASE_NOTES.md](RELEASE_NOTES.md).

![Sobia overview with synthetic demo settings](docs/screenshots/overview.png)

*Browser preview using synthetic demo settings and no real game installation.*

## What works now

- **Quiet, readable appearance.** Obsidian Amethyst uses near-black neutral
  slate surfaces with high-contrast text and a restrained lavender accent.
  Midnight Iris, Aubergine Dusk, Graphite Monochrome, and Paper Lilac are included. A customizer
  derives a full palette from four base colors, previews it live, and refuses
  to save combinations that fail the contrast checks.
- **Comfortable scale.** Sobia opens at **115% zoom**. The top bar has
  `− / % / +` controls, and `Ctrl` + mouse wheel or `Ctrl` + `+` / `-` / `0`
  adjust and reset zoom like a browser. The setting is remembered. The
  browser demo mirrors it with CSS zoom, viewport compensation and
  effective-width layout bands so controls stay visible and clipped edges are
  avoided at supported zoom levels. At medium/high zoom the header switches to
  a dense single row instead of dropping the navigation onto a second line.
- **Explained settings.** Graphics, Display & HDR, Controls, HUD & overlay,
  Launch, and Advanced pages group real LMB 0.9.1 controls with plain-language
  descriptions, units, baselines, and application timing.
- **Essentials first, power when you want it.** Settings pages open their main
  section first and tuck specialist sections below with changed counts still
  visible. **Show all** expands every section and is remembered. Any section
  header can still be toggled directly, and search always covers every setting.
- **Calm, physical feedback.** Accordion sections fold and unfold with an eased
  height transition instead of snapping. When a setting becomes changed, its
  badge and baseline line unfold smoothly rather than pushing the list down in
  one jump. Saves disable controls without dimming the whole studio, saved
  confirmations dismiss themselves after a few seconds (hover or focus pauses
  them so Undo remains reachable), and the filled Play glyph is crisp at
  fractional zoom with clearer secondary action icons.
- **Safety warnings where they matter.** Enabling Tree Tessellation shows
  LMB's own foliage/GPU-overhead warning inline, keeps that section visible,
  and offers a one-click **Disable Tree Tessellation** action. Disabling it is
  an ordinary reversible write with the same backup and timed Undo feedback.
- **Real LMB profiles.** The Profiles page offers LMB 0.9.1's five built-in
  presets: PS5 Pro, Xbox Series X, Xbox Series S, Low-Spec 8 GB, and High-End
  PC. Applying one after confirmation resets the preset-owned quality values
  and the whole `[raw_block]` table (including unrecognised raw keys, matching
  upstream ownership), updates the console target and quality fingerprint,
  and leaves personal HDR targets, controls, paths and startup overrides alone.
  Writes use the same lock, backup, atomic replace and verification path as
  edits. A missing or stale stamp is shown honestly as a modified profile.
- **Portable modified profiles.** Export the current tuning as a validated
  LMB-style TOML profile through a native save dialog; import one through a
  printable preview and confirmation. Imports are limited to 2 MiB, validated
  by LMB's parser, and apply only portable values present in the file.
  Machine-specific paths and unsupported fields are ignored. LMB's portable
  allowlist includes some display/HDR, controls and HUD values, so an imported
  file can update those when present; exports are not a full `lmb.toml` backup.
  The keyboard and mouse preset list also exposes LMB's genuine `vodka` choice
  again, alongside `default`, `classic` and `custom`.
  The **synthetic browser preview shows Profiles read-only** — applying,
  exporting and importing are enabled only in the packaged desktop app, where
  they use native dialogs and real validation.
- **Changed, with ownership.** A single view compares the current file with
  the selected preset or factory baseline. Revert one setting, a section, or
  everything after confirmation. The latest saved change also has a one-step
  **Undo** in its confirmation toast.
- **HDR scene and floor controls, without HUD-brightness overrides.** Sobia
  exposes LMB's HDR tone-mapping and peak target, scene paper-white startup
  override, and near-black floor cleanup. It deliberately does **not** offer
  Sobia's former HUD paper-white override: testing showed it did not reliably
  lower HUD brightness on real hardware, so that control was removed. An older
  stored `LARP_HDR_PAPER_WHITE` override is preserved until the HDR studio's
  **Clear legacy HUD override** action removes it. LMB's own HUD brightness
  settings remain authoritative.
- **Peak brightness from the main display.** The HDR studio also shows LMB's
  HDR peak-brightness target. While Windows HDR is active, Sobia reads the
  primary display's peak from Windows and captures it into
  `display.hdr_peak_nits` (with Undo). While HDR is off, Windows only exposes
  an SDR desktop value, so Sobia leaves your saved peak alone and offers a
  **Refresh from display** action for when HDR is active.
- **NVIDIA RTX HDR overlap control.** On the Display & HDR page Sobia reads the
  game's own NVIDIA driver profile (through NVAPI) and reports whether RTX HDR
  is active there. **Disable RTX HDR for this game…** explains that changing a
  driver profile requires administrator rights, then Windows shows a UAC
  prompt. Sobia backs up the original driver values before writing and offers
  Restore. It never changes global profiles or games other than the detected
  target. This driver integration is independent of LMB's configuration and
  is only active when NVAPI exposes that game profile.
- **Signature-verified Sobia updates.** The refresh button in the top bar
  checks GitHub Releases for a newer Sobia build. A release must provide a
  signed `latest.json`; Sobia verifies its Ed25519 signature with the embedded
  public key, checks the installer size and SHA-256, downloads it to a private
  staging folder, then asks again before launching the installer. The manifest
  signature is separate from Windows Authenticode signing. Updating Sobia never updates, migrates, or
  rewrites LMB; an older/unknown LMB installation stays on its existing
  read-only compatibility path.
- **Optional community DLC compatibility fix.** On the Launch page Sobia can
  download the `larp_runtime.zip` release asset from
  [nevardasilva/lmb-truekeys-bridge](https://github.com/nevardasilva/lmb-truekeys-bridge),
  verify its pinned SHA-256, and extract only `larp_runtime.dll` into Sobia's
  own application-data folder. It then writes just
  `[overrides] LARP_RUNTIME_DLL` (absolute path) through the normal locked,
  backed-up TOML transaction. Sobia does not bundle, re-host, or modify the
  DLL, and the launcher discloses its upstream repository, release, license,
  and unsigned third-party status before download. **Only the DLC fix is
  integrated; the TrueKeys bridge from the same repository is not.** Disabling
  removes the override and leaves the cached DLL untouched. If another tool
  already owns `LARP_RUNTIME_DLL`, Sobia refuses to overwrite or remove it.
- **A more distinctive mark.** The launcher icon and in-app logo depict a
  chilled glass of creamy white sobia with a bold plum **S** drawn in the milk,
  on aubergine glass with a violet halo. One SVG renders the Windows, macOS and
  PNG icon sizes.
- **Lossless, guarded writes.** Sobia preserves comments, ordering, unknown
  keys, CRLF-only line endings, and a UTF-8 BOM where present. Mixed-ending
  input is shown read-only rather than rewritten. Every write checks format strictness
  and revision, takes LMB's start lock, backs up the original outside the
  install, then replaces the file atomically and verifies bytes.
- **Official launch.** **Play** runs the install's own
  `larp-launcher.exe --play` from its root with no console or native launcher
  window exposed on the normal path. Sobia observes the process, disables
  editing while LMB holds its lock and the native launch state says it is
  running, re-attaches after a renderer reload, reloads settings when the
  session ends, and shows a local, bounded log excerpt on failure. If LMB
  itself raises a native error dialog, Sobia cannot dismiss it. **LMB's own
  runtime keeps its HDR automation:** with LMB's Automatic HDR detection
  enabled, it turns Windows
  HDR on for the game on the selected monitor and turns it off again when the
  game ends, but only if it was the one that switched it on. Sobia does not
  toggle Windows HDR itself and does not change those LMB settings.
- **Memory saver while playing.** On the Launch page, **Close Sobia while you
  play** is on by default. After a short grace check that LMB is still running,
  Sobia closes its window to release WebView memory; the independently running
  LMB process continues. Reopening Sobia after the session reloads the saved
  settings. If LMB exits or reports failure during the grace period, Sobia
  stays open with the status/error. Turn the preference off to keep live
  status, log access and automatic post-exit reload. This is a local Sobia
  preference stored in WebView storage, never a write to `lmb.toml`.
- **Find anything, then see it.** Search across settings, their descriptions,
  paths, and values with `Ctrl+K` from a rounded input well. Choosing a result
  opens its section, scrolls the setting to the centre, moves focus, and
  leaves a visible spotlight ring around the matched row so you never have to
  scan the tab for it.

![Changed view showing custom settings compared with LMB 0.9.1 defaults](docs/screenshots/changed-default-baseline.png)

*Changed view against the **LMB 0.9.1 defaults** baseline with no built-in preset identified. Every row shows its old and new value, and each one can be reverted individually without touching the rest of the file. Captured from a synthetic profile in the browser preview; `lmb.toml` was not edited.*

![Profiles page with verified active status and preview-only guards in the browser demo](docs/screenshots/profiles.png)

*Profiles in the browser preview are read-only; the packaged app enables them with native save/open dialogs.*

![Rounded search field showing cross-page shadow matches](docs/screenshots/search.png)

![Independent HDR controls](docs/screenshots/hdr.png)

## HDR and launch limits

- Scene paper-white and black-floor values are **startup targets**, not a
  measurement of photons or monitor output. LMB 0.9.1 resolves explicit
  startup overrides before its normal coupled Paper White path.
- Peak brightness is also a target. Windows' active-HDR report depends on the
  display, driver, and Windows HDR Calibration, and can be a full-scale value
  rather than the panel's measured capability. Treat the captured number as a
  practical highlight ceiling and adjust it if your panel needs a different
  value.
- LMB's native Paper White control (in F10 for the live session) affects HUD
  and scene together. Sobia no longer offers a HUD-only brightness override:
  hardware testing showed it did not reliably lower measured HUD luminance.
- “Black floor 0” is LMB's near-black cleanup parameter, not a guarantee that
  every pixel is physically black and not a full-range brightness control.
- **The reported VRR flicker is attributed to the LMB launcher's own UI, not
  the game.** The operator diagnosis is that LMB's launcher uses VRR for its
  own UI; on OLED displays that can disturb gamma and appear as brightness
  flicker before the game is running. Sobia did not instrument this symptom
  independently. Sobia's
  **Play** action uses LMB's official headless `--play` path, so that launcher
  UI is not shown. Whether this fully avoids the symptom across every GPU,
  driver, and display combination has **not** yet been verified on real
  hardware; check on your display.
- Sobia supports the 0.9.1 install contract. Other versions and incompatible
  tolerant syntax are displayed read-only and are not launchable from Sobia.

## Not included yet

- An Authenticode-signed installer or a macOS/Linux build.
- A backup browser, multi-step undo/redo history, or custom-theme import/export.
- Remaining release hardening: legacy LMB migration/numeric-alias coverage,
  complete unknown-key baselines, HDR summary coverage for extra non-managed
  override aliases, and capability minimization,
  and a full screen-reader review. See [testing](docs/testing.md) for the
  maintained list.

Sobia deliberately leaves install preparation, texture baking, mod
management, saves, achievements, shader-cache repair, and LMB updates to LMB.

## Requirements

- Windows 10/11 x64 with WebView2
- A prepared LMB 0.9.1 installation with `lmb.toml` and its official launcher
- For development: Node.js 24+, npm, Rust (CI uses 1.100.1), and the MSVC C++
  build tools

## Development

From a clone:

```powershell
git config core.hooksPath .githooks
npm ci
npm run tauri -- dev
```

The repository's local pre-push hook refuses direct updates to `main`; changes
land through pull requests. Do not run automated tests against a real game
installation or the real runtime executable.

```powershell
npm run check       # types, lint, 60 unit/component tests, build, formatting, notices
npm run test:e2e    # 5 browser UI checks with screenshots (needs Edge)
cargo test --workspace  # 92 Rust tests
npx tauri build --debug --no-bundle
```

Quality gates, synthetic fixtures, and current verification gaps are detailed
in [docs/testing.md](docs/testing.md). Contributor expectations are in
[CONTRIBUTING.md](CONTRIBUTING.md).

## Documentation

- [Architecture](docs/architecture.md) — boundaries, data flow, and ownership
- [LMB compatibility](docs/lmb-compatibility.md) — verified contract and HDR
  behavior
- [Design system](docs/design-system.md) — palette, layout, motion, and themes
- [Testing](docs/testing.md) — coverage and what still needs real hardware
- [Decisions](docs/decisions/) — architecture decision records
- [Credits](CREDITS.md) — upstream and dependency attribution
- [Third-party notices](THIRD_PARTY_NOTICES.txt) — generated license inventory

## Credits and license

Sobia and Larp More Better are licensed under
[GPL-3.0-or-later](LICENSE), and LMB is © its respective contributors. See
[CREDITS.md](CREDITS.md) for reused upstream code, third-party dependencies,
and their licenses. Sobia is independent and is not endorsed by the LMB
maintainers, any game publisher, or any display manufacturer.
