# Sobia design system

## Direction

Sobia should feel quiet, dense, quick, and legible. The reference screenshots
show the usefulness of a compact settings rail, a focused detail card, clear
group headings, and one obvious Play action. Sobia uses that information
architecture, paired with Sobia's own identity, marks, styling, and original
copy. No third-party brand assets are reused.

The default identity is **Obsidian Amethyst**: near-black neutral slate
surfaces, crisp high-contrast type, and a restrained lavender accent. Keeping
large surfaces nearly neutral avoids the muddy violet-on-violet tint that made
small text harder to read. It should be comfortable for long sessions in a dim
room, not neon or high-glare.

## Core tokens

| Token | Default | Purpose |
|---|---|---|
| `--color-canvas` | `#090a0f` | Window background |
| `--color-surface` | `#12141c` | Main panels |
| `--color-raised` | `#1a1d27` | Cards, fields, selected rows |
| `--color-hover` | `#252938` | Hover/pressed highlight |
| `--color-border` | `#343948` | Dividers and field borders |
| `--color-border-strong` | `#505872` | Focused or emphasized containers |
| `--color-text` | `#f7f7fc` | Headings and values |
| `--color-text-secondary` | `#d1d4e1` | Labels and descriptions |
| `--color-text-muted` | `#a7acc0` | Hints and metadata |
| `--color-accent` | `#a98cfb` | Primary actions and active indicators |
| `--color-accent-strong` | `#c0a9ff` | Hover/selected accents |
| `--color-accent-ink` | `#140c26` | Text on accent fills |
| `--color-accent-soft` | `#2c2742` | Tonal chips and selected backgrounds |
| `--color-success` | `#7bdfb9` | Healthy/ready state |
| `--color-warning` | `#efca83` | Caution or restart required |
| `--color-danger` | `#ff92a3` | Errors and destructive actions |
| `--color-focus` | `#d6c4ff` | Keyboard focus ring |

Themes override semantic tokens, not individual component colors. Derived
tints use paired token colors so changing an accent does not leave an
unreadable button label. The implemented model is four base colors—canvas,
surface, accent, and text—plus a chosen base palette. Every other token is
derived from those. A custom theme cannot be saved unless its checks for
primary/secondary text, accent ink, and focus/control contrast all pass.

## Typography

- Use locally bundled, OFL-licensed fonts or carefully chosen system fallbacks;
  do not fetch fonts at runtime.
- Headings: compact, slightly tight, confident; use uppercase sparingly for
  navigation and small eyebrow labels.
- Body: descriptions render at 12 px and control text at 13 px before page
  zoom, with generous line height. The interface opens at **115% zoom** so
  small rail metadata stays comfortable on high-resolution displays. Values
  are tabular where alignment matters.
- Monospace is reserved for file paths, numeric diagnostics, and raw values.

## Layout

- Top application bar: Sobia wordmark, page navigation for Profiles, Graphics,
  Display & HDR, Controls, HUD & overlay, Launch, and Advanced; a visible
  zoom control, compact search trigger, Changed badge, and appearance button.
  Zoom supports Ctrl + mouse wheel, Ctrl + `+`/`-`, and Ctrl + `0` to reset.
  Native desktop zoom uses the WebView zoom API with the
  `core:webview:allow-set-webview-zoom` capability; the browser demo mirrors
  it with CSS zoom, viewport-width compensation, and effective-width layout
  bands that mirror native breakpoints because CSS zoom does not change media
  queries. The browser demo shows Profiles read-only rather than simulating
  real preset mutations.
- Main column: Overview hero/cards or a page title, plain-language description,
  then collapsible sections. Settings pages default to **Essentials**: the
  first section is open, specialist sections are tucked below with their
  changed counts still visible, and **Show all** expands everything and is
  remembered. Search always covers every setting. Each row pairs a label and
  explanation with its control, baseline, timing badge, and changed marker.
- Profiles replaces the right context card with a five-card built-in preset
  picker, an active/modified status strip, and a modified-profile card for
  native TOML export and validated import.
- Right context card: explains the active page or hovered/focused setting,
  including value, source, baseline, timing, and an option to revert. It is
  hidden below 1000 px so the workspace stays usable at the 1040 px Tauri
  minimum window width.
- Persistent footer: ready/running/read-only state, baseline summary, version,
  Reload, and Play. While a launch is running the action shows progress and
  settings are disabled. No decorative element competes with Play.
- Keyboard path: `Ctrl+K` opens search, arrow keys move results, Enter selects,
  Escape closes dialogs/search, and all inputs use native roles and visible
  focus. The search field sits in a 15 px rounded well with a focus-within
  ring rather than a square outline. Choosing a result opens its section,
  scrolls the setting to centre, moves focus, and keeps a visible spotlight
  ring for 2.6 seconds. Collapsed sections remain operable by keyboard.

## Motion

- 120–180 ms ease-out for small state transitions; avoid constant motion.
- Accordion bodies stay mounted inside an inert `0fr → 1fr` grid-row transition
  (about 220–280 ms ease-out) so folding and unfolding reveals content smoothly.
  Changed badges expand their width and opacity, and the baseline line unfolds
  in its own row, so a save eases the nearby content down instead of snapping.
  Sections with a safety warning open by default in Essentials mode.
- While a write is in flight, controls are functionally disabled but the
  `.is-writing` shell class keeps their opacity and accent fills intact; only
  the pointer/cursor indicates work. This avoids a whole-studio flash on every
  change.
- Respect `prefers-reduced-motion`. A “reduce motion” preference is also
  offered in Sobia settings.
- Avoid backdrop blur and expensive full-window effects. They are unnecessary
  background GPU work and can obscure text.
- A lower-GPU compatibility option may disable compositor-heavy effects. The
  reported VRR gamma/brightness flicker comes from the LMB launcher using VRR
  for its own UI on OLED displays, not from the game. Sobia avoids presenting
  that launcher UI and uses LMB's headless `--play` path. Whether that prevents
  the symptom for every display and driver still has to be verified on real
  hardware, not inferred from screenshots.

## Controls and feedback

- Every input has a visible label, a description, and keyboard focus style.
- Toggles show state both by position and accessible `checked` semantics.
- Select menus display the friendly label but commit the stable value.
- Numeric fields show units and range hints. Draft edits do not write per
  keystroke; commit on blur/Enter or explicit Apply.
- Saved feedback is subtle and announced with a live role. Non-error toasts,
  including ones with Undo, dismiss after 6.5 seconds; hovering or focusing the
  toast pauses that timer so Undo remains reachable. Field errors explain the
  accepted range; launch failures stay in an alert card until dismissed and keep
  the explanatory log behind an explicit **Show log excerpt** action.
- Primary action glyphs use solid fills without outlining strokes so they stay
  crisp at fractional zoom. Play shows a spinner while starting, and the
  low-priority Reload icon uses the simpler 14 px RotateCw outline.
- Tree Tessellation enabled mirrors LMB's warning verbatim, uses a tinted
  warning-border card inside the setting list, and offers the one-click
  **Disable Tree Tessellation** action.
- Reset/revert controls name exactly what will change. Unknown/raw values are
  never silently discarded.
- Color is never the only carrier of a state.

## Theme model

Themes are saved locally in WebView preference storage. A built-in theme is a
versioned semantic token set. A custom theme is data: name, base palette, and
four colors. The editor offers color pickers, live preview, contrast
diagnostics, and Save. Five presets ship: Obsidian Amethyst (default), Midnight
Iris, Aubergine Dusk, Graphite Monochrome (a pure black-and-white dark option),
and Paper Lilac.

Themes are data, not CSS from disk: no arbitrary style injection, remote
imports, or scripts. JSON import/export and multiple custom-theme slots are
not implemented in this preview.
