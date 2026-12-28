# AGENTS.md — Sobia

Read this first. Sobia is a separate, themeable launcher and settings studio for
Larp More Better (LMB). It is not an LMB fork and must not rewrite game/runtime
binaries.

## Read first

1. [README](README.md) — product scope and quick start.
2. [Architecture](docs/architecture.md) — process boundaries and data ownership.
3. [LMB compatibility](docs/lmb-compatibility.md) — the supported contract.
4. [Design system](docs/design-system.md) — visual and accessibility rules.
5. [Testing](docs/testing.md) — verification requirements.
6. `docs/local/WORKING.md` — machine/session-local notes when present. This
   directory is ignored by Git and must never be committed.

## Non-negotiable rules

- **Different project, not a fork.** Sobia is its own GPL-3.0-or-later app. Do
  not copy LMB runtime binaries, bundle the game, or present endorsement by LMB
  or any other project or publisher. Reuse small, attributed upstream source
  only where documented.
- **Respect the user's data.** `lmb.toml` belongs to the user and LMB. Preserve
  comments, ordering, unknown keys/sections, raw values, and overrides when
  editing. Never replace the document from a lossy object model.
- **No unlocked or unverified writes.** Hold LMB's `.launcher-start.lock`,
  compare the loaded revision before writing, write atomically, and retain a
  recovery copy outside the LMB install. Prefer read-only mode over guessing.
- **Never test against a real settings file.** Tests and screenshots use
  fixtures/temp directories. Real-install checks require explicit intent and a
  discovery pass first.
- **Do not launch `larp.exe` as a probe.** In the shipped 0.9.1 build, a
  source-declared `settings-schema --json` path launched the game instead of
  printing a schema. Launch is an explicit user action only, normally through
  `larp-launcher.exe --play` hidden by Sobia.
- **PR-only main.** Never push or commit directly to `main`; branch, commit
  coherent units, push the branch, open a PR, verify checks, then merge through
  GitHub. The tracked pre-push hook is a local guard. The remote ruleset must be
  enabled as soon as the repository is public or the account supports it on a
  private repository.
- **No personal data in tracked files.** No local drive paths, usernames,
  tokens, logs from a real machine, or screenshots containing private data.
  Session-specific notes go in ignored `docs/local/`.
- **Docs outlive context.** After a decision, a discovered contract, or a
  substantive implementation change, update the relevant tracked doc. Record
  current state, evidence, and next steps in `docs/local/WORKING.md` before
  switching work. Do not rely on chat memory surviving compaction.
- **Verify before claiming.** Run focused and relevant full checks. State what
  was actually run and what was not. Automated fixtures cannot prove VRR
  behavior on a monitor or a physical nits measurement. The operator-reported
  VRR gamma flicker is attributed to the LMB launcher's own UI using VRR, not
  to the game; Sobia has not independently instrumented it. Verify Sobia's
  headless path on real hardware before claiming the symptom is gone.
- **Audit independently.** Before a substantial merge, use subagents for at
  least schema/config safety, security/launch-boundary review, and UI/accessibility
  review as applicable. Assign disjoint scopes, ask for evidence, and record
  findings and follow-up tests. The root agent owns final integration.

## Product guardrails

- Scope is settings editing plus launching an already prepared LMB install.
  Do not reimplement Native Setup, texture baking, compiler setup, mod
  management, saves, achievements, shader-cache repair, or the LMB updater.
- The v1 backend contract targets LMB 0.9.1 first. Version-specific knowledge
  stays behind the LMB adapter. Unknown versions open read-only rather than
  receiving guessed writes.
- Sobia's default palette is near-black with purple/lavender accents. Theme
  tokens live in CSS custom properties. Never copy third-party logos, art,
  fonts, or brand assets. Use the user-supplied reference screenshots only for
  high-level layout cues; Sobia's identity is its own.
- Do not name or credit the discontinued launcher that inspired the reference
  screenshots. The public repository should refer only to Sobia's original
  design and its documented upstreams.
- Call **LMB's own headless `--play` entry point** for normal launches. Do not
  reimplement release signature checks, launch policy, or runtime invocation in
  the UI.
- Sobia does not offer a HUD-brightness override: hardware testing showed the
  startup `LARP_HDR_PAPER_WHITE` override did not reliably lower measured HUD
  luminance, so that control was removed. Keep scene paper-white and
  black-floor cleanup; never present a coupled Paper White value as HUD-only.
- GPL-3.0-or-later with accurate credits is required. Check dependency licenses
  before adding packages; keep the notices current.

## Architecture orientation

- `src/` — React/TypeScript UI; it renders a neutral model and never reads or
  writes files directly.
- `src-tauri/` — desktop shell and narrow Tauri commands; no generic shell or
  arbitrary filesystem command exposed to the webview.
- `crates/sobia-lmb/` — pure Rust LMB discovery, document model, policy, and
  launch planning; deterministic tests, no Tauri dependency.
- `docs/` — public engineering documentation. `docs/local/` is exclusively for
  private working notes.
- `.github/workflows/` — repeatable checks. Dependencies are locked in
  `package-lock.json` and `Cargo.lock`.

## Working sequence

1. Update or read the timeline task and `docs/local/WORKING.md`.
2. Make the smallest vertical change that delivers one outcome on a feature
   branch.
3. Add tests for success, refusal, and recovery paths.
4. Run formatting, lint, type checks, unit/integration tests, and a build.
5. Update affected docs and the local working log.
6. Commit one logical change. Push the branch (the pre-push hook blocks main).
7. Open a PR using the template, wait for checks, merge through GitHub, then
   delete the branch and update local `main`.

## Definition of done

A change is done when behavior is implemented, documented, tested, and verified
by actual command output; no secret or local-only material is tracked; docs and
credits are accurate; and the PR is merged through the protected workflow. If a
check cannot run, the handoff names it and explains the residual risk.
