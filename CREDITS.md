# Credits and third-party notices

Sobia is an independent project. It is not endorsed by or affiliated with the
Larp More Better maintainers, Rockstar Games, or any game publisher.

## Design and compatibility references

- **[Larp More Better](https://github.com/larp-more-better/larp-more-better)** —
  GPL-3.0-or-later. LMB's settings format, vocabulary, and documented behavior
  are the basis for Sobia's adapter. Sobia reads and edits an existing LMB
  install and invokes LMB's own headless launch path. It does not bundle the LMB
  runtime. Any incorporated source is identified below and in the relevant
  files, with the upstream copyright and license retained.
- **User-supplied layout references.** The reference screenshots informed only
  high-level layout ideas: a dense settings area, a focused detail card, and a
  clear Play action. Sobia's visual identity, wording, layout, and default
  palette are original. Icons and bundled fonts come from the credited
  third-party projects below. No third-party code, logos, artwork, or brand
  assets were taken from those screenshots.

## Software

Sobia vendors a small snapshot of LMB's pure
[`larp-settings-core`](https://github.com/larp-more-better/larp-more-better/tree/v0.9.1/launcher/crates/larp-settings-core)
crate at tag `v0.9.1` for parsing, metadata, presets, and contract tests. Its
provenance, GPL-3.0-or-later license, and rustfmt-only changes to three Rust
files are recorded in
[`third_party/lmb/UPSTREAM.md`](third_party/lmb/UPSTREAM.md). No LMB runtime
binaries are bundled.

The optional DLC compatibility fix is **not bundled or redistributed** by
Sobia. At the user's explicit request Sobia downloads the public
`larp_runtime.zip` release asset from
[nevardasilva/lmb-truekeys-bridge](https://github.com/nevardasilva/lmb-truekeys-bridge),
licenses that upstream project under **GPL-3.0-or-later**, verifies the pinned
SHA-256 and extracts `larp_runtime.dll` into the user's Sobia application-data
folder. Sobia's integration manages only the `LARP_RUNTIME_DLL` override and
does not include the TrueKeys bridge. Upstream authors retain copyright; the
downloaded DLL is unsigned third-party software.

Sobia uses [Tauri](https://tauri.app/) and its official dialog/API packages
(MIT or Apache-2.0), React and React DOM (MIT), Vite (MIT), TypeScript
(Apache-2.0), Vitest (MIT), Playwright (Apache-2.0), Lucide icons (ISC),
Manrope and JetBrains Mono via Fontsource (SIL OFL-1.1), Rust crates under
their respective licenses (the current Windows graph includes MIT,
Apache-2.0, MPL-2.0, Unicode-3.0, Zlib, BSD, and Unlicense terms), and npm
packages pinned in `package-lock.json`.

[`THIRD_PARTY_NOTICES.txt`](THIRD_PARTY_NOTICES.txt) is the generated,
human-readable inventory of the 262 resolved Rust packages for the Windows x64
normal/build graph and the 10 listed npm packages (8 runtime plus 2 type-only entries), with 175 unique
license texts. It is produced by `npm run notices` from local package sources.
Six crates.io archives omit their license files; their upstream project texts
are supplied under [`scripts/licenses/`](scripts/licenses/README.md) or reused
from another package in the same project. Run `npm run notices` after changing
dependencies; `npm run notices:check` fails if the checked-in notice is stale.
The lockfile selection includes eight runtime npm packages plus two type-only
packages; other development-only npm packages and non-Windows Rust targets are
outside this inventory. Any future binary installer must ship this notice and the notices
required by its bundler. Source-level attribution for the upstream snapshot is
in [`third_party/lmb/UPSTREAM.md`](third_party/lmb/UPSTREAM.md), beside the
retained GPL license copy.

The full license for Sobia is in [LICENSE](LICENSE), and the project is
copyright 2026 Sobia contributors.
