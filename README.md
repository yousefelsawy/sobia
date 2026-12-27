# Sobia

**A calmer, themeable settings studio and launcher for
[Larp More Better](https://github.com/larp-more-better/larp-more-better).**

Sobia is an independent desktop layer for an existing LMB installation. It
edits the settings you already share with LMB, explains what they do, shows
what differs from the selected baseline, and launches the game through LMB's
own headless path. It is not an LMB fork and does not ship a game or runtime.

> **Status:** pre-release development. The first supported contract is LMB
> 0.9.1 on Windows x64. Screenshots, download artifacts, and release notes will
> be added here as milestones land.

## Planned first release

- A quiet near-black and amethyst interface that can be recoloured, with
  accessible presets and a local theme editor.
- Graphics, display/HDR, controls, launch, and advanced settings with readable
  descriptions and search.
- A **Changed** view with a truthful baseline, per-setting revert, section
  resets, and undo.
- Independent HDR controls: HUD paper white, scene paper white, and black-floor
  cleanup without the coupled slider surprise.
- Safe, lossless editing of `lmb.toml`, with locking, backups, and clear
  conflict handling.
- One obvious **Play** action powered by the official hidden
  `larp-launcher.exe --play` path.

Sobia deliberately leaves install preparation, texture baking, mod management,
saves, achievements, shader-cache repair, and LMB updates to LMB.

## Requirements

- Windows 10/11 x64 with WebView2 (already present on current Windows systems)
- A working, prepared LMB 0.9.1 installation
- For development: Node.js 24+, npm, Rust 1.88+, and the MSVC C++ build tools

## Development

From a clone:

```powershell
git config core.hooksPath .githooks
npm ci
npm run tauri -- dev
```

Quality gates and test details are in [docs/testing.md](docs/testing.md).
Contributor workflow and commit expectations are in
[CONTRIBUTING.md](CONTRIBUTING.md).

## Documentation

- [Architecture](docs/architecture.md) — boundaries, data flow, and ownership
- [LMB compatibility](docs/lmb-compatibility.md) — supported contract and HDR
  behaviour
- [Design system](docs/design-system.md) — palette, layout, motion, themes
- [Testing](docs/testing.md) — what must be verified
- [Decisions](docs/decisions/) — architecture decision records
- [Credits](CREDITS.md) — upstream and dependency attribution

## License

Sobia is licensed under [GPL-3.0-or-later](LICENSE). LMB is also
GPL-3.0-or-later. Sobia is independent and is not endorsed by the LMB
maintainers or any game publisher.
Sobia - a calm, themeable launcher and settings studio for Larp More Better
