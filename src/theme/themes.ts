import { contrastRatio, mix, normalizeHex, readableInk } from "./color";

export interface ThemeColors {
  canvas: string;
  surface: string;
  raised: string;
  hover: string;
  border: string;
  borderStrong: string;
  text: string;
  textSecondary: string;
  textMuted: string;
  accent: string;
  accentStrong: string;
  accentInk: string;
  accentSoft: string;
  success: string;
  warning: string;
  danger: string;
  focus: string;
}

export interface ThemeDefinition {
  id: string;
  name: string;
  description: string;
  mode: "dark" | "light";
  colors: ThemeColors;
  builtin: boolean;
}

export interface CustomThemeInput {
  name: string;
  baseId: string;
  canvas: string;
  surface: string;
  accent: string;
  text: string;
}

export interface ThemeState {
  themeId: string;
  custom?: CustomThemeInput;
}

export interface ContrastCheck {
  id: string;
  label: string;
  foreground: string;
  background: string;
  minimum: number;
  ratio: number;
  passes: boolean;
}

export const THEME_TOKEN_VARIABLES: Record<keyof ThemeColors, string> = {
  canvas: "--color-canvas",
  surface: "--color-surface",
  raised: "--color-raised",
  hover: "--color-hover",
  border: "--color-border",
  borderStrong: "--color-border-strong",
  text: "--color-text",
  textSecondary: "--color-text-secondary",
  textMuted: "--color-text-muted",
  accent: "--color-accent",
  accentStrong: "--color-accent-strong",
  accentInk: "--color-accent-ink",
  accentSoft: "--color-accent-soft",
  success: "--color-success",
  warning: "--color-warning",
  danger: "--color-danger",
  focus: "--color-focus",
};

export const BUILTIN_THEMES: readonly ThemeDefinition[] = [
  {
    id: "obsidian-amethyst",
    name: "Obsidian Amethyst",
    description: "Near-black neutral slate with quiet lavender accents. Sobia's default.",
    mode: "dark",
    builtin: true,
    colors: {
      canvas: "#090a0f",
      surface: "#12141c",
      raised: "#1a1d27",
      hover: "#252938",
      border: "#343948",
      borderStrong: "#505872",
      text: "#f7f7fc",
      textSecondary: "#d1d4e1",
      textMuted: "#a7acc0",
      accent: "#a98cfb",
      accentStrong: "#c0a9ff",
      accentInk: "#140c26",
      accentSoft: "#2c2742",
      success: "#7bdfb9",
      warning: "#efca83",
      danger: "#ff92a3",
      focus: "#d6c4ff",
    },
  },
  {
    id: "midnight-iris",
    name: "Midnight Iris",
    description: "Deep blue-black with a clean periwinkle highlight.",
    mode: "dark",
    builtin: true,
    colors: {
      canvas: "#070b13",
      surface: "#0d1421",
      raised: "#141f31",
      hover: "#1b2a42",
      border: "#243550",
      borderStrong: "#385275",
      text: "#eef3ff",
      textSecondary: "#b9c8e2",
      textMuted: "#8b9cb9",
      accent: "#8fb0ff",
      accentStrong: "#afc7ff",
      accentInk: "#09142d",
      accentSoft: "#1b2c4d",
      success: "#77d8c0",
      warning: "#ebc982",
      danger: "#ff94a2",
      focus: "#c4d7ff",
    },
  },
  {
    id: "aubergine-dusk",
    name: "Aubergine Dusk",
    description: "Warm plum darkness with a muted rose-lilac accent.",
    mode: "dark",
    builtin: true,
    colors: {
      canvas: "#0d080b",
      surface: "#160f14",
      raised: "#20161d",
      hover: "#2c1e28",
      border: "#3c2a36",
      borderStrong: "#583c4a",
      text: "#f7eff2",
      textSecondary: "#d2bec7",
      textMuted: "#a48c99",
      accent: "#e8a3bf",
      accentStrong: "#f3b8d0",
      accentInk: "#321321",
      accentSoft: "#3d2432",
      success: "#7ad6b5",
      warning: "#edc67a",
      danger: "#ff8f9e",
      focus: "#f6c9dc",
    },
  },
  {
    id: "graphite-monochrome",
    name: "Graphite Monochrome",
    description: "Stark ink and porcelain on pure graphite — a black-and-white dark studio.",
    mode: "dark",
    builtin: true,
    colors: {
      canvas: "#080808",
      surface: "#111111",
      raised: "#1a1a1a",
      hover: "#272727",
      border: "#363636",
      borderStrong: "#5a5a5a",
      text: "#fafafa",
      textSecondary: "#d5d5d5",
      textMuted: "#aaaaaa",
      accent: "#e6e6e6",
      accentStrong: "#ffffff",
      accentInk: "#111111",
      accentSoft: "#303030",
      success: "#9cdcc5",
      warning: "#ead29a",
      danger: "#f5a6ad",
      focus: "#ffffff",
    },
  },
  {
    id: "paper-lilac",
    name: "Paper Lilac",
    description: "A light, low-glare option for bright rooms.",
    mode: "light",
    builtin: true,
    colors: {
      canvas: "#f3edf9",
      surface: "#fffaff",
      raised: "#f5edfc",
      hover: "#e9daf7",
      border: "#d9c8e8",
      borderStrong: "#ac8dca",
      text: "#20132f",
      textSecondary: "#4e3b63",
      textMuted: "#68557b",
      accent: "#6c3fcf",
      accentStrong: "#5931ae",
      accentInk: "#fffaff",
      accentSoft: "#eadfff",
      success: "#136b57",
      warning: "#80520c",
      danger: "#a52e47",
      focus: "#6135bd",
    },
  },
];

export const DEFAULT_THEME_ID = BUILTIN_THEMES[0]!.id;

const CORE_COLOR_KEYS = ["canvas", "surface", "accent", "text"] as const;

export function validateCustomTheme(input: CustomThemeInput): string | null {
  const name = input.name.trim();
  if (!name) return "Give the theme a name.";
  if (name.length > 48) return "Theme names can be at most 48 characters.";
  if (!BUILTIN_THEMES.some((theme) => theme.id === input.baseId)) {
    return "Choose a built-in base theme.";
  }
  for (const key of CORE_COLOR_KEYS) {
    if (!normalizeHex(input[key])) return `Choose a valid six-digit color for ${key}.`;
  }
  return null;
}

/** Derive the supporting tokens from four base colors and a built-in theme. */
export function deriveThemeColors(input: CustomThemeInput): ThemeColors {
  const base = BUILTIN_THEMES.find((theme) => theme.id === input.baseId) ?? BUILTIN_THEMES[0]!;
  const canvas = normalizeHex(input.canvas) ?? base.colors.canvas;
  const surface = normalizeHex(input.surface) ?? base.colors.surface;
  const accent = normalizeHex(input.accent) ?? base.colors.accent;
  const text = normalizeHex(input.text) ?? base.colors.text;
  const semanticBackgrounds = [canvas, surface];

  return {
    canvas,
    surface,
    raised: mix(surface, text, 0.055),
    hover: mix(surface, accent, 0.14),
    border: mix(surface, text, 0.14),
    borderStrong: mix(surface, accent, 0.34),
    text,
    textSecondary: mix(text, surface, 0.2),
    textMuted: mix(text, surface, 0.39),
    accent,
    accentStrong: mix(accent, text, 0.18),
    accentInk: readableInk(accent),
    accentSoft: mix(surface, accent, 0.22),
    success: ensureReadable(base.colors.success, semanticBackgrounds, 0.09),
    warning: ensureReadable(base.colors.warning, semanticBackgrounds, 0.08),
    danger: ensureReadable(base.colors.danger, semanticBackgrounds, 0.1),
    focus: mix(text, accent, 0.4),
  };
}

function ensureReadable(
  color: string,
  backgrounds: string[],
  tintWeight: number,
  minimum = 4.5,
): string {
  const surface = backgrounds[1]!;
  const towards =
    contrastRatio("#ffffff", surface) >= contrastRatio("#000000", surface) ? "#ffffff" : "#000000";
  let candidate = color;
  for (let step = 0; step <= 20; step += 1) {
    const tinted = mix(surface, candidate, tintWeight);
    if (
      backgrounds.every((background) => contrastRatio(candidate, background) >= minimum) &&
      contrastRatio(candidate, tinted) >= minimum
    ) {
      return candidate;
    }
    candidate = mix(color, towards, (step + 1) * 0.05);
  }
  return candidate;
}

export function buildCustomTheme(input: CustomThemeInput): ThemeDefinition {
  const base = BUILTIN_THEMES.find((theme) => theme.id === input.baseId) ?? BUILTIN_THEMES[0]!;
  return {
    id: "custom",
    name: input.name.trim() || "Custom",
    description: `Custom colors based on ${base.name}.`,
    mode: base.mode,
    colors: deriveThemeColors(input),
    builtin: false,
  };
}

export function allThemes(state?: ThemeState): ThemeDefinition[] {
  return state?.custom ? [...BUILTIN_THEMES, buildCustomTheme(state.custom)] : [...BUILTIN_THEMES];
}

export function resolveTheme(state: ThemeState): ThemeDefinition {
  const themes = allThemes(state);
  return themes.find((theme) => theme.id === state.themeId) ?? BUILTIN_THEMES[0]!;
}

export function defaultCustomTheme(baseId = DEFAULT_THEME_ID): CustomThemeInput {
  const base = BUILTIN_THEMES.find((theme) => theme.id === baseId) ?? BUILTIN_THEMES[0]!;
  return {
    name: "My Amethyst",
    baseId: base.id,
    canvas: base.colors.canvas,
    surface: base.colors.surface,
    accent: base.colors.accent,
    text: base.colors.text,
  };
}

export function evaluateThemeContrast(colors: ThemeColors): ContrastCheck[] {
  const checks: Array<Omit<ContrastCheck, "ratio" | "passes">> = [
    {
      id: "text-canvas",
      label: "Primary text on canvas",
      foreground: "text",
      background: "canvas",
      minimum: 7,
    },
    {
      id: "text-surface",
      label: "Primary text on surfaces",
      foreground: "text",
      background: "surface",
      minimum: 7,
    },
    {
      id: "secondary-surface",
      label: "Secondary text on surfaces",
      foreground: "textSecondary",
      background: "surface",
      minimum: 4.5,
    },
    {
      id: "muted-surface",
      label: "Muted text on surfaces",
      foreground: "textMuted",
      background: "surface",
      minimum: 4.5,
    },
    {
      id: "ink-accent",
      label: "Text on accent buttons",
      foreground: "accentInk",
      background: "accent",
      minimum: 4.5,
    },
    {
      id: "accent-surface",
      label: "Accent indicators on surfaces",
      foreground: "accent",
      background: "surface",
      minimum: 3,
    },
    {
      id: "success-surface",
      label: "Success text on surfaces",
      foreground: "success",
      background: "surface",
      minimum: 4.5,
    },
    {
      id: "warning-surface",
      label: "Warning text on surfaces",
      foreground: "warning",
      background: "surface",
      minimum: 4.5,
    },
    {
      id: "danger-surface",
      label: "Danger text on surfaces",
      foreground: "danger",
      background: "surface",
      minimum: 4.5,
    },
    {
      id: "success-canvas",
      label: "Success text on canvas",
      foreground: "success",
      background: "canvas",
      minimum: 4.5,
    },
    {
      id: "warning-canvas",
      label: "Warning text on canvas",
      foreground: "warning",
      background: "canvas",
      minimum: 4.5,
    },
    {
      id: "danger-canvas",
      label: "Danger text on canvas",
      foreground: "danger",
      background: "canvas",
      minimum: 4.5,
    },
  ];
  const tinted = [
    {
      id: "success-tint",
      label: "Success text on the status tint",
      foreground: colors.success,
      background: mix(colors.surface, colors.success, 0.09),
    },
    {
      id: "warning-tint",
      label: "Warning text on the notice tint",
      foreground: colors.warning,
      background: mix(colors.surface, colors.warning, 0.08),
    },
    {
      id: "danger-tint",
      label: "Danger text on a danger tint",
      foreground: colors.danger,
      background: mix(colors.surface, colors.danger, 0.1),
    },
  ].map(({ id, label, foreground, background }) => ({
    id,
    label,
    foreground,
    background,
    minimum: 4.5,
  }));
  return [
    ...checks.map((check) => {
      const ratio = contrastRatio(
        colors[check.foreground as keyof ThemeColors],
        colors[check.background as keyof ThemeColors],
      );
      return { ...check, ratio, passes: ratio >= check.minimum };
    }),
    ...tinted.map((check) => {
      const ratio = contrastRatio(check.foreground, check.background);
      return { ...check, ratio, passes: ratio >= check.minimum };
    }),
  ];
}
