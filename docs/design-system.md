# Sobia design system

## Direction

Sobia should feel quiet, dense, quick, and legible. The reference screenshots
show the usefulness of a compact settings rail, a focused detail card, clear
group headings, and one obvious Play action. Sobia uses that information
architecture, paired with Sobia's own identity, marks, styling, and original
copy. No third-party brand assets are reused.

The default identity is **Obsidian Amethyst**: near-black violet surfaces,
lavender type, and a restrained violet accent. It should be comfortable for
long sessions in a dim room, not neon or high-glare.

## Core tokens

| Token | Default | Purpose |
|---|---|---|
| `--bg-canvas` | `#09080d` | Window background |
| `--bg-surface` | `#100e17` | Main panels |
| `--bg-raised` | `#17131f` | Cards, fields, selected rows |
| `--bg-hover` | `#1e192b` | Hover/pressed highlight |
| `--border-subtle` | `#292237` | Dividers and field borders |
| `--border-strong` | `#3a3150` | Focused or emphasized containers |
| `--text-primary` | `#f3effb` | Headings and values |
| `--text-secondary` | `#b9b0cd` | Labels and descriptions |
| `--text-muted` | `#857b9c` | Hints and metadata |
| `--accent` | `#9b7cff` | Primary actions and active indicators |
| `--accent-strong` | `#b196ff` | Hover/selected accents |
| `--accent-ink` | `#140e22` | Text on accent fills |
| `--accent-soft` | `#2a2142` | Tonal chips and selected backgrounds |
| `--success` | `#72dfb5` | Healthy/ready state |
| `--warning` | `#f1c56f` | Caution or restart required |
| `--danger` | `#ff889a` | Errors and destructive actions |
| `--focus` | `#cdbbff` | Keyboard focus ring |

Themes override semantic tokens, not individual component colors. Derived
tints use color-mix or explicit paired tokens so changing an accent does not
leave an unreadable button label. Custom themes must pass contrast checks for
primary text, secondary text, and accent-ink before saving.

## Typography

- Use locally bundled, OFL-licensed fonts or carefully chosen system fallbacks;
  do not fetch fonts at runtime.
- Headings: compact, slightly tight, confident; use uppercase sparingly for
  navigation and small eyebrow labels.
- Body: 13–15 px interface text, generous line height. Values are tabular
  where alignment matters.
- Monospace is reserved for file paths, numeric diagnostics, and raw values.

## Layout

- Top application bar: Sobia wordmark, primary navigation, install status, and
  a compact search trigger.
- Left settings rail: grouped categories with clear labels; selected state is
  visible without relying on color alone.
- Main panel: page title, short description, then rows. Each row pairs a
  human label and one-paragraph explanation with its control.
- Right context card (wide windows): explains the active group, baseline, or
  setting impact. On narrow windows it collapses below the content.
- Persistent footer: current install/preset, changed count, and Play. The
  changed badge opens the Changed page. No decorative element competes with
  Play.
- Minimum supported window size must remain usable with keyboard only.

## Motion

- 120–180 ms ease-out for small state transitions; avoid constant motion.
- No layout-shifting animation when toggling a setting.
- Respect `prefers-reduced-motion`. A “reduce motion” preference is also
  offered in Sobia settings.
- Avoid backdrop blur and expensive full-window effects. They are unnecessary
  background GPU work and can obscure text.
- A lower-GPU compatibility option may disable compositor-heavy effects. VRR
  behavior must be verified on real hardware, not inferred from screenshots.

## Controls and feedback

- Every input has a visible label, a description, and keyboard focus style.
- Toggles show state both by position and accessible `checked` semantics.
- Select menus display the friendly label but commit the stable value.
- Numeric fields show units and range hints. Draft edits do not write per
  keystroke; commit on blur/Enter or explicit Apply.
- Saved feedback is subtle and announced with a live region. Errors stay until
  acknowledged and explain recovery.
- Reset/revert controls name exactly what will change. Unknown/raw values are
  never silently discarded.
- Color is never the only carrier of a state.

## Theme model

Themes are saved locally. A theme consists of named color tokens and metadata
(name, dark/light base, author, version). The editor offers color pickers plus
live preview and contrast diagnostics. Sobia ships several accessible presets,
with Obsidian Amethyst as the default.

Themes are data, not CSS from disk: no arbitrary style injection, remote
imports, or scripts. Export is plain JSON and import validates token names and
color values.
