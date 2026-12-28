# Contributing to Sobia

Thanks for helping make LMB less painful to configure. Sobia is a settings and
launch layer, not a fork of Larp More Better.

## Ground rules

- Be respectful and specific. Discuss behavior and evidence, not people.
- Read [AGENTS.md](AGENTS.md) and the relevant documents in [docs](docs/) first.
- Never post a real LMB configuration, account name, local path, or log without
  reviewing it for private information. Use synthetic fixtures.
- Use GPL-3.0-or-later-compatible code and assets and update
  [CREDITS.md](CREDITS.md) when reuse deserves credit.

## Branches and commits

`main` is PR-only. Use a short-lived branch named for the outcome, for example
`feat/changed-tab`, `fix/hdr-reset`, or `docs/lmb-contract`.

Keep each commit focused on one logical change. Write imperative, conventional
messages such as:

```text
feat(lmb): preserve unknown keys when changing a setting
fix(launch): release the wait state when the launcher exits with an error
docs(hdr): explain scene paper-white startup target and HUD boundaries
```

Do not mix formatting-only churn with behavior changes. Never commit generated
build output, local notes (`docs/local/`), credentials, or machine-specific
paths.

## Pull requests

1. Explain the problem and the one coherent change.
2. Add or update focused tests, including refusal and recovery paths where
   relevant.
3. For UI changes, include current screenshots at a normal and a narrow size.
4. Update the tracked docs when behavior or compatibility changes.
5. Run the checks in [docs/testing.md](docs/testing.md).
6. Open the PR, resolve review threads, wait for required checks, and merge via
   GitHub. Do not push directly to `main`.

The GitHub CLI is convenient:

```sh
git switch -c feat/short-name
git add -A
git commit
git push -u origin feat/short-name
gh pr create --base main --fill
```

On a fresh clone, enable the local guard once:

```sh
git config core.hooksPath .githooks
```

The hook only blocks direct pushes to `main`; it is not a substitute for review
or CI.

## Coding expectations

- Keep version-specific LMB knowledge in `crates/sobia-lmb` and the Tauri
  boundary thin. Do not scatter TOML keys across React components.
- Prefer pure functions and typed data over global state. Return structured
  errors that the UI can explain and act on.
- Preserve data first: unknown fields, comments, values, ordering, and newline
  style survive editing. Never let a failed write leave a partial file.
- Accessibility is part of the feature: labels, focus, keyboard operation,
  reduced motion, and sufficient contrast.
- Small dependencies need a reason. Review licenses and maintenance before
  adding one, and update lockfiles in the same PR.

## Reporting security issues

Do not open a public issue containing an exploit, credentials, or a private
configuration. Contact the repository owner through GitHub's private reporting
channel when it is available.
