# Testing and verification

Sobia's promise is not just that a control renders. It must preserve user data,
refuse unsafe writes, and launch only when the user asks. Tests are organized
by risk, and completion notes say what actually ran.

## Safety rules for tests

- Never read or write the real `lmb.toml` in an automated test.
- Use temporary directories and synthetic fixtures only.
- Do not invoke `larp.exe` in tests or probes. It is the game runtime.
- Launch tests use a harmless stub executable or an explicitly mocked process
  boundary. The stub is not an LMB runtime and is never shipped.
- Screenshots use synthetic paths and no personal data.
- No real game launch is performed without explicit operator intent.

## Automated coverage now

### Rust: pure adapter and Tauri boundary

`cargo test --workspace` currently runs **91 tests**:

- **30 adapter tests** in `sobia-lmb` (24 integration, 6 core unit tests):
  install detection and contract gate;
  baseline and HDR summary; preserving comments, unknown keys, ordering, BOM
  and CRLF; backup creation; stale revision, bad input, duplicate and unknown
  path refusal; independent HUD/scene/floor edits and resets; raw-block typing;
  real OS lock sharing; unknown-version and tolerant-syntax read-only behavior;
  mixed-ending input kept read-only without rewriting; malformed/missing files;
  an oversized manifest refused from its file metadata
  before loading; and atomic replacement with no leftover temp file.
  HDR regressions cover separate HUD (150) and scene (203) fallbacks, coupled
  Paper White, mixed-case startup overrides, `[graphics.game]` black-floor
  ownership, and explicit override removal. Preset identity is checked against
  LMB's quality-settings SHA-256 fingerprint: a missing or stale stamp is
  labelled an unverified reference rather than the active preset.
  Feedback-round regressions cover restoring the real `vodka` control choice;
  applying a built-in profile through the same lock/backup/atomic transaction
  while preserving comments, unknown tables and personal HDR values and
  removing unknown keys from the upstream-owned raw table; and exporting,
  validating and importing a portable modified profile. The round trip asserts
  that graphics plus portable display/HDR, controls and HUD values actually
  change and restore, that `meta.profile` and unknown raw keys absent from the
  sparse import survive, and that malformed or empty profiles are rejected.
  The real save/open dialogs, Rust-owned selection-file reading and native zoom
  still need packaged desktop smoke checks.
- **4 Tauri boundary-policy tests**: stable error mapping, package identity,
  rejection of settings writes while a managed launch is running, and guarded
  export destinations that refuse the live `lmb.toml` (including extensionless
  names) while replacing confirmed export files atomically.
- **6 launch-boundary tests**: single-flight state transitions, outcome
  recording, refusal of an unverified folder without spawning, log allow-list
  and known-file selection, bounded tail handling even for large logs, and
  rejection of traversal/symlinked log candidates on supported systems.
- **2 display-detection tests**: luminance rounding/bounds and a real local
  probe that only reports a peak while Windows HDR is active.
- **31 RTX HDR module tests** and **12 signed-updater tests** (see the summary
  after the frontend list below). Both modules are synthetic and perform no
  live NVIDIA write, elevated launch, real download, or installer run.
- **6 DLC-fix integration tests**: ZIP extraction for stored/deflated entries,
  CRC/truncation/duplicate rejection, pinned upstream metadata, and managed
  path comparison. The pinned real archive was separately verified against
  the ignored `SOBIA_DLC_TEST_ARCHIVE` fixture test without executing the DLL.

One launch test compiles a tiny stub launcher with the local Rust compiler into
a temporary synthetic LMB 0.9.1 folder, then runs the **real production spawn
path**. It verifies that the stub receives only `--play`, runs with the fixture
as its working directory, returns success and is reported as `exited`, then
returns exit code 17 and is reported as `failed` with its bounded log excerpt
available. This proves process plumbing and argument/cwd discipline. It does
not prove that Windows actually hid a window (that needs native visual smoke)
and it does not launch LMB or the game.

### Frontend

`npm test` currently runs **60 Vitest tests** in seven files:

- 14 color/contrast/WCAG unit tests (including semantic status colors on
  custom raw and tinted surfaces) and 3 theme-storage tests;
- 5 synthetic demo-bridge tests (typed snapshot, independent HDR update,
  stale-revision rejection, startup-override reset, and preview-only profile
  methods refusing to fake a verified change);
- 2 setting-control tests for editable and read-only unset raw booleans;
- 18 React integration tests: overview, editing scene paper white without showing a HUD brightness control,
  floor, focus staying in a numeric control after Enter, Escape cancelling an
  invalid draft, Changed revert with confirmation, `Ctrl+K` search focusing the
  chosen setting, search and confirmation focus traps with opener restoration,
  built-in theme persistence, and seeding a custom palette from a new base;
  the search focus request is also checked not to replay after another
  setting saves, and a confirmed revert restores focus to a stable fallback.
  The feedback additions verify the search spotlight class; applying a
  built-in profile with confirmation and a current-profile indicator;
  a native-shaped bridge contract for built-in apply and export/import with
  confirmation and focus restoration; honest browser-preview read-only
  profiles; 115% default zoom with Ctrl+wheel,
  Ctrl+- and reset controls and persistent 115% storage; and Essentials-first
  sections with a remembered Show all choice. Motion/guardrail additions check
  the crisp zero-stroke filled Play icon, the inline Tree Tessellation warning
  copied from upstream LMB plus its one-click disable path, real-timer
  auto-dismissal of an Undo-bearing saved toast, the transient `is-writing`
  shell state during a delayed save, and persistence of the new Graphite
  Monochrome dark theme.
- 11 launch-flow React tests with a mocked native bridge: launching with the
  chosen root, disabling edits and reloading after exit, showing a failed
  launch and reading a log only on request, recovering when the start call
  itself rejects, and re-attaching after a renderer boot or a backend
  `launchInProgress` refusal while keeping editing locked. Two more cover
  automatic peak capture from an HDR-active primary display and preserving the
  saved value while HDR is off. The native window disables WebView browser
  accelerator keys so DevTools reload shortcuts are not part of the app.
  Two regression tests cover a failed status lookup during in-progress
  recovery and during boot: both remain locked and retry instead of releasing
  editing on an unproven failure. Auto-close additions verify that an enabled
  running session calls the close command after its grace delay, and a
  disabled preference never closes the window.
- 7 release-feature component tests: administrator-rights confirmation and
  elevated RTX HDR disable, refusal not reported as success, honest unavailable
  update feed with LMB version visible, and download/verify followed by a
  separate explicit installer confirmation; upstream DLC-fix disclosure and
  confirmation, refusal to overwrite a foreign `LARP_RUNTIME_DLL`, and the
  accessible memory-saver switch with on/off explanations.

Rust has **91 workspace tests**: 30 adapter tests (24 integration + 6 unit) and
61 Tauri-side tests. The Tauri total includes 31 synthetic RTX HDR tests
(struct layouts, DWORD ownership, backup round trips, corruption, inherited
values, profile mismatch, elevation and script quoting) and 12 updater tests
(signed manifest canonical bytes, Ed25519 verification, path/asset validation,
version ordering, loopback downloads, hashes and staging), plus 6 DLC-fix
archive/path tests. These suites never
write a live NVIDIA profile, modify LMB, or run an installer. Read-only NVAPI
probe results on the current machine are recorded separately as hardware
verification evidence; they are not a substitute for synthetic unit tests.

`npm run test:e2e` runs **5 Playwright checks** against the Vite harness using
the installed Microsoft Edge. They cover Overview, Display & HDR, Graphics,
Changed, Appearance, and Profiles at 1440×900; usable compact layout at
1080×760 with compact layout, topbar/footer/Play bounds and no horizontal page
overflow; preview-only Profiles and the rounded search field; and visible zoom
controls at 115–175% with effective-width bands, no outer scroll on desktop
breakpoints, wrapped mobile navigation and persistent reset. A non-reduced
motion check samples the accordion's in-progress height across frames, checks
the animated changed badge and baseline line, and exercises the Tree
Tessellation guardrail through its disable action. Screenshots are
saved under ignored
`artifacts/screenshots/`. Reviewed copies used by the README live in
`docs/screenshots/`.

### Build checks

- `npm run check`: TypeScript strict check, ESLint, all Vitest tests, Vite
  production build, Prettier check, and a deterministic third-party notice
  freshness check.
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`.
- `npx tauri build --debug --no-bundle` builds the native debug app at
  `target/debug/sobia.exe`. A signed/release bundle has not been produced yet.

### License notices

`npm run notices` regenerates [`THIRD_PARTY_NOTICES.txt`](../THIRD_PARTY_NOTICES.txt)
from `package-lock.json`, installed runtime npm packages, `Cargo.lock`, and
Cargo registry sources for the resolved Windows x64 normal/build graph. The
current output covers 262 Rust packages and 10 listed npm packages with 175
unique license texts; every included package has a text reference. Six crates
whose published archives omit license files use upstream project texts copied
under [`scripts/licenses/`](../scripts/licenses/README.md); two further crates
reuse donor texts from other packages in the same project. The generator is
deterministic (`npm run notices:check`). The lockfile selection includes eight
runtime npm packages plus two type-only packages; other development-only npm
packages and non-Windows targets are intentionally outside this source
distribution inventory. Binary packaging still must ship the notice and any additional
notices required by the bundler.

## Still required before release

- **Native window smoke** against the synthetic fixture with the built app:
  folder picker, rendering in WebView2, edit → file diff, failure panel, and
  reopening the last folder. This was not completed at the last automated
  checkpoint and must be recorded when done.
- **Feedback-round native verification**: exercise the native profile save
  and open dialogs against temporary synthetic files, confirm the WebView
  `setZoom` capability changes the packaged window's zoom and layout, and
  check the 1080-minimum window at non-default zoom levels. The automated
  checks cover the adapter transaction, bridge contract, browser fallback and
  browser-demo flows only; they do not replace this packaged-window smoke.
- **Operator-controlled real-install check**: load the real folder read-only,
  optionally make a confirmed edit to a backed-up path, and verify Sobia's Play
  action starts the official LMB headless flow with no native launcher window.
  This has not yet been run for this build. Do not perform it without the user
  present and aware.
- **VRR and luminance verification** on the real display. The reported VRR
  gamma/brightness flicker comes from the LMB launcher using VRR for its own UI
  on OLED displays, not from the game. Sobia's headless launch avoids showing
  that launcher UI, but headless tests, screenshots, configuration readback,
  and logs cannot prove the symptom is gone or measure nits. Check on the real
  display, and use the LMB startup log for chosen values as evidence of
  configuration propagation only.
- **Remediate remaining audit findings**: independent schema/write, desktop
  security, UI/accessibility, and release reviews were followed by a second
  independent regression audit of the fixes. Fixed areas include HDR
  fallback/black-floor/case semantics, launch reattachment and direct-write
  refusal, bounded manifest reads, stable control focus, modal focus traps,
  semantic contrast for raw and tinted surfaces, theme-preview/base seeding,
  preset stamp verification, mixed-newline read-only handling, automatic
  restore after read-back verification failure, and bounded/log-path-safe
  reads. The regression pass added fail-closed unknown launch states, stopped
  search-focus replay, and covered focus fallbacks and read-only unset values.
  Still open or explicitly limited: legacy numeric migration and complete
  unknown-key baselines; HDR summary does not interpret arbitrary non-managed
  `[overrides]` aliases; legacy preset stamps are conservatively unverified;
  growth tail may lag newest bytes; waiter-error/gate/path TOCTOU are local
  defense-in-depth notes; capability minimization; SHA-pinned Actions;
  any remaining small targets at maximum zoom; and manual screen-reader review. No release claim
  until these are resolved or accepted.
- Additional visual/error-state coverage: first-run welcome/error, locked
  read-only presentation, launch failure panel, malformed config, custom theme
  validation failures, and the packaged window's minimum size.

## Commands

Run these from the repository root:

```sh
npm run check
npm run test:e2e
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npx tauri build --debug --no-bundle
```

GitHub CI runs the frontend gates (including browser UI checks with Edge) and
the Rust gates on `windows-latest`. Native packaging and hardware verification
remain separate operator checks.

## Evidence standard

A completion note says what ran, what passed, and what could not be checked.
“Should work” is not evidence. Manual checks record the date, build/commit,
LMB version, display, and observed result in ignored `docs/local/WORKING.md`.
Public docs record only generic, non-personal verification steps and outcomes.
