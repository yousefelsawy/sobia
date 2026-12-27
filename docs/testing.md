# Testing and verification

Sobia's promise is not just that a control renders. It must preserve user data,
refuse unsafe writes, and launch only when the user asks. Tests are organized by
risk.

## Safety rules for tests

- Never read or write the real `lmb.toml` in an automated test.
- Use temporary directories and synthetic fixtures only.
- Do not invoke `larp.exe` in tests or probes. It is the game runtime.
- Launch tests use a stub executable or an explicitly mocked process boundary.
- Screenshots use fixture installs with synthetic paths and no personal data.
- No real launch is performed without explicit operator intent.

## Required layers

### Rust unit tests (`cargo test`)

- version/layout detection, including unsupported and malformed installs;
- tolerant settings parsing as supported by the contract;
- round-trip preservation of comments, unknown keys, ordering, raw values, and
  line endings where applicable;
- allowed values, ranges, and cross-field invariants;
- baseline computation and reset ownership (quality vs personal settings);
- HDR split: changing HUD luminance never changes scene luminance or black
  floor, and generated startup overrides are exact;
- revision conflicts, lock ownership, atomic write failure recovery, backup
  retention, and malformed input refusal;
- launch plan arguments, working directory, hidden process behavior, exit-code
  handling, and error messages.

### Frontend checks

- TypeScript strict type check and ESLint;
- component/state tests for filters, search, changed counts, editing drafts,
  reset confirmation, undo/redo, rejection rollback, and theme contrast;
- keyboard navigation and accessible name/role checks on primary flows.

### Visual verification

- Render deterministic fixture states in a browser test harness at a wide
  desktop size and a compact size.
- Capture screenshots for review; update intentional visual baselines only in
  a PR that explains the change.
- Verify the default Obsidian Amethyst palette, empty/install setup, populated
  settings, Changed view, HDR page, custom theme, and error states.

### Desktop/native smoke

- Launch the built Tauri app against a fixture directory.
- Confirm the window is usable, the selected install is displayed, and edits
  produce the intended file diff.
- Run the real-install launch check separately, only on an operator-controlled
  install and with the user aware. Confirm the native UI does not appear.
- Visually check for flicker on the real VRR monitor. Screenshots and headless
  tests cannot establish that result.
- Check the LMB startup log for the chosen HUD/scene values after a launch. This
  confirms configuration propagation only, not measured luminance.

## Commands

Run these from the repository root:

```sh
npm run typecheck
npm run lint
npm test
npm run test:e2e
npm run build
npm run format
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Native packaging is a separate command because it is slower than the fast
checks. `npm run check` runs the frontend type, lint, test, build, and format
steps together. GitHub CI runs both the frontend and Rust sets on Windows.

The adapter tests create isolated temporary install fixtures, including fake
manifests and a stub launcher. They never point at a real LMB installation and
never execute the stub. The lock test takes the real OS file lock on its
fixture, proving that Sobia treats a held LMB start lock as read-only.

Browser UI checks run against the Vite harness with the synthetic demo bridge
in `src/demo/`. They use the installed Microsoft Edge through Playwright, check
primary navigation and overflow at 1440×900 and 1080×760, and save screenshots
under ignored `artifacts/screenshots/`. These are visual-regression review
artifacts; they are not committed by default.

## Evidence standard

A completion note says what ran, what passed, and what could not be checked.
“Should work” is not evidence. Manual checks record the date, build/commit,
LMB version, display, and observed result in ignored `docs/local/WORKING.md`.
Public docs record only generic, non-personal verification steps and outcomes.
