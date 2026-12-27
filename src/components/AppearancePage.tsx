import { Check, Eye, Palette, RotateCcw, Save, X } from "lucide-react";
import { useMemo, useState } from "react";

import {
  allThemes,
  buildCustomTheme,
  BUILTIN_THEMES,
  defaultCustomTheme,
  evaluateThemeContrast,
  validateCustomTheme,
  type CustomThemeInput,
} from "../theme/themes";
import type { ThemeController } from "../theme/useTheme";

interface AppearancePageProps {
  theme: ThemeController;
  reducedMotion: boolean | null;
  onReducedMotionChange: (value: boolean | null) => void;
}

const COLOR_FIELDS: Array<{
  key: "canvas" | "surface" | "accent" | "text";
  label: string;
  hint: string;
}> = [
  { key: "canvas", label: "Canvas", hint: "The deepest background" },
  { key: "surface", label: "Surface", hint: "Cards, rails, and inputs" },
  { key: "accent", label: "Accent", hint: "Actions, focus, and highlights" },
  { key: "text", label: "Text", hint: "Primary labels and values" },
];

export function AppearancePage({
  theme,
  reducedMotion,
  onReducedMotionChange,
}: AppearancePageProps) {
  const themes = useMemo(() => allThemes(theme.state), [theme.state]);
  const baseDraft = useMemo<CustomThemeInput>(() => {
    if (theme.state.themeId === "custom" && theme.state.custom) return theme.state.custom;
    // Always derive the cancelling draft from the saved theme, never from a
    // preview currently rendering the saved custom palette over a built-in.
    const baseId = BUILTIN_THEMES.some((candidate) => candidate.id === theme.state.themeId)
      ? theme.state.themeId
      : "obsidian-amethyst";
    return defaultCustomTheme(baseId);
  }, [theme.state]);
  const [draft, setDraft] = useState<CustomThemeInput>(baseDraft);
  const [message, setMessage] = useState<string | null>(null);
  const preview = useMemo(() => buildCustomTheme(draft), [draft]);
  const checks = useMemo(() => evaluateThemeContrast(preview.colors), [preview.colors]);
  const issue = validateCustomTheme(draft);
  const previewing = theme.previewing;

  const editDraft = (next: CustomThemeInput) => {
    setDraft(next);
    setMessage(null);
    theme.previewCustomTheme(next);
  };

  const chooseTheme = (themeId: string) => {
    setMessage(null);
    theme.selectTheme(themeId);
    if (themeId === "custom" && theme.state.custom) {
      setDraft(theme.state.custom);
    } else if (themeId !== "custom") {
      setDraft(defaultCustomTheme(themeId));
    }
  };

  const save = () => {
    const error = theme.saveCustomTheme(draft);
    setMessage(error ?? "Custom theme saved and applied.");
  };

  const cancelPreview = () => {
    theme.selectTheme(theme.state.themeId);
    setDraft(baseDraft);
    setMessage(null);
  };

  return (
    <div className="page appearance-page">
      <div className="page-heading">
        <div>
          <div className="eyebrow">APPEARANCE</div>
          <h1>Make Sobia feel like yours.</h1>
          <p className="page-subtitle">
            Near-black and amethyst is the default, but every surface starts with four colors. Pick
            a palette or tune your own — contrast is checked before it can be saved.
          </p>
        </div>
        <div className="page-heading__meta">
          <span className="meta-pill">{previewing ? "Live preview" : theme.theme.name}</span>
        </div>
      </div>

      <section className="appearance-block" aria-labelledby="built-in-themes-title">
        <div className="appearance-block__head">
          <div>
            <h2 id="built-in-themes-title">Built-in palettes</h2>
            <p>Each one is checked for readable text and controls.</p>
          </div>
        </div>
        <div className="theme-grid">
          {themes.map((candidate) => {
            const selected = theme.theme.id === candidate.id;
            return (
              <button
                key={candidate.id}
                type="button"
                className={`theme-card${selected ? " is-selected" : ""}`}
                aria-pressed={selected}
                onClick={() => chooseTheme(candidate.id)}
              >
                <span
                  className="theme-preview"
                  style={{ background: candidate.colors.canvas }}
                  aria-hidden="true"
                >
                  <span
                    className="theme-preview__surface"
                    style={{ background: candidate.colors.surface }}
                  >
                    <span
                      className="theme-preview__line"
                      style={{ background: candidate.colors.text }}
                    />
                    <span
                      className="theme-preview__line theme-preview__line--short"
                      style={{ background: candidate.colors.textMuted }}
                    />
                    <span
                      className="theme-preview__pill"
                      style={{ background: candidate.colors.accent }}
                    />
                  </span>
                </span>
                <span className="theme-card__copy">
                  <span className="theme-card__name">
                    {candidate.name}
                    {selected && <Check size={14} aria-hidden="true" />}
                  </span>
                  <span className="theme-card__desc">{candidate.description}</span>
                  <span className="theme-card__meta">
                    {candidate.builtin ? (candidate.mode === "dark" ? "Dark" : "Light") : "Custom"}
                  </span>
                </span>
              </button>
            );
          })}
        </div>
      </section>

      <section className="appearance-block" aria-labelledby="theme-studio-title">
        <div className="appearance-block__head">
          <div>
            <h2 id="theme-studio-title">Color studio</h2>
            <p>Four base colors generate the rest. Preview changes live before saving.</p>
          </div>
          {previewing && (
            <span className="preview-badge">
              <Eye size={14} aria-hidden="true" />
              Previewing
            </span>
          )}
        </div>
        <div className="studio-grid">
          <div className="studio-form">
            <label className="form-field">
              <span className="form-label">Theme name</span>
              <input
                className="field"
                value={draft.name}
                maxLength={48}
                onChange={(event) => editDraft({ ...draft, name: event.currentTarget.value })}
              />
            </label>
            <label className="form-field">
              <span className="form-label">Start from</span>
              <div className="select-wrap">
                <select
                  className="field select"
                  value={draft.baseId}
                  onChange={(event) => {
                    const next = defaultCustomTheme(event.currentTarget.value);
                    editDraft({ ...next, name: draft.name });
                  }}
                >
                  {BUILTIN_THEMES.map((candidate) => (
                    <option key={candidate.id} value={candidate.id}>
                      {candidate.name}
                    </option>
                  ))}
                </select>
                <span className="select-chevron" aria-hidden="true">
                  ▾
                </span>
              </div>
            </label>
            <div className="color-fields">
              {COLOR_FIELDS.map((field) => (
                <label className="color-field" key={field.key}>
                  <span className="color-field__swatch" style={{ background: draft[field.key] }}>
                    <input
                      type="color"
                      value={draft[field.key]}
                      aria-label={`${field.label} color`}
                      onChange={(event) =>
                        editDraft({ ...draft, [field.key]: event.currentTarget.value })
                      }
                    />
                  </span>
                  <span className="color-field__copy">
                    <span className="color-field__label">{field.label}</span>
                    <span className="color-field__hint">{field.hint}</span>
                  </span>
                  <code className="color-field__hex">{draft[field.key]}</code>
                </label>
              ))}
            </div>
            {issue && <p className="inline-error">{issue}</p>}
            {message && (
              <p
                className={`inline-message${issue || !theme.contrastPasses ? " is-error" : ""}`}
                role="status"
              >
                {message}
              </p>
            )}
            <div className="studio-actions">
              <button
                type="button"
                className="button button--primary"
                disabled={Boolean(issue) || !theme.contrastPasses}
                onClick={save}
              >
                <Save size={15} aria-hidden="true" />
                Save custom theme
              </button>
              {previewing && (
                <button type="button" className="button button--quiet" onClick={cancelPreview}>
                  <X size={15} aria-hidden="true" />
                  Cancel preview
                </button>
              )}
              {theme.state.custom && (
                <button
                  type="button"
                  className="button button--quiet"
                  onClick={() => {
                    theme.clearCustomTheme();
                    setDraft(defaultCustomTheme());
                    setMessage(null);
                  }}
                >
                  <RotateCcw size={14} aria-hidden="true" />
                  Forget custom
                </button>
              )}
            </div>
          </div>

          <div className="studio-preview-card">
            <div className="preview-canvas" style={{ background: preview.colors.canvas }}>
              <div className="preview-surface" style={{ background: preview.colors.surface }}>
                <div className="preview-kicker" style={{ color: preview.colors.accent }}>
                  <Palette size={13} aria-hidden="true" />
                  LIVE PALETTE
                </div>
                <div className="preview-heading" style={{ color: preview.colors.text }}>
                  Your settings, your atmosphere.
                </div>
                <div className="preview-body" style={{ color: preview.colors.textSecondary }}>
                  A calmer way to adjust LMB.
                </div>
                <div className="preview-controls">
                  <span className="preview-chip" style={{ color: preview.colors.textMuted }}>
                    Not set
                  </span>
                  <span className="preview-switch" style={{ background: preview.colors.accent }}>
                    <span style={{ background: preview.colors.accentInk }} />
                  </span>
                </div>
                <div className="preview-pill-row">
                  <span
                    className="preview-pill"
                    style={{ background: preview.colors.accent, color: preview.colors.accentInk }}
                  >
                    Save changes
                  </span>
                  <span
                    className="preview-pill preview-pill--ghost"
                    style={{ color: preview.colors.text, borderColor: preview.colors.borderStrong }}
                  >
                    Undo
                  </span>
                </div>
              </div>
            </div>
            <div className="contrast-list" role="group" aria-label="Contrast checks">
              <div className="contrast-title">Contrast checks</div>
              {checks.map((check) => (
                <div className="contrast-row" key={check.id}>
                  <span>{check.label}</span>
                  <span className={`contrast-ratio${check.passes ? "" : " is-failing"}`}>
                    {check.ratio.toFixed(2)}:1
                    {check.passes ? (
                      <Check size={12} aria-hidden="true" />
                    ) : (
                      <X size={12} aria-hidden="true" />
                    )}
                  </span>
                </div>
              ))}
              <p className="contrast-footnote">
                Ratios are WCAG contrast against generated tokens at their target levels (7:1 for
                primary text, 4.5:1 for body text and status colors, 3:1 for indicators). Every
                check, including status colors on their tinted backgrounds, must pass before saving.
              </p>
            </div>
          </div>
        </div>
      </section>

      <section
        className="appearance-block appearance-block--compact"
        aria-labelledby="motion-title"
      >
        <div className="appearance-block__head">
          <div>
            <h2 id="motion-title">Motion</h2>
            <p>Reduce transitions if you prefer a quieter interface.</p>
          </div>
        </div>
        <div className="segmented" role="group" aria-label="Motion preference">
          {[
            { value: null, label: "Follow system" },
            { value: true, label: "Reduce motion" },
            { value: false, label: "Full motion" },
          ].map((option) => (
            <button
              key={String(option.value)}
              type="button"
              className={`segment${reducedMotion === option.value ? " is-selected" : ""}`}
              aria-pressed={reducedMotion === option.value}
              onClick={() => onReducedMotionChange(option.value)}
            >
              {option.label}
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
