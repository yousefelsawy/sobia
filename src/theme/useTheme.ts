import { useCallback, useEffect, useMemo, useState } from "react";

import {
  buildCustomTheme,
  evaluateThemeContrast,
  resolveTheme,
  THEME_TOKEN_VARIABLES,
  validateCustomTheme,
  type CustomThemeInput,
  type ThemeDefinition,
  type ThemeState,
} from "./themes";
import { loadThemeState, saveThemeState } from "./themeStorage";

export interface ThemeController {
  theme: ThemeDefinition;
  state: ThemeState;
  contrastPasses: boolean;
  previewing: boolean;
  selectTheme: (themeId: string) => void;
  previewCustomTheme: (input: CustomThemeInput) => void;
  saveCustomTheme: (input: CustomThemeInput) => string | null;
  clearCustomTheme: () => void;
}

export function applyTheme(theme: ThemeDefinition, root: HTMLElement = document.documentElement) {
  for (const [key, cssVariable] of Object.entries(THEME_TOKEN_VARIABLES)) {
    root.style.setProperty(cssVariable, theme.colors[key as keyof typeof theme.colors]);
  }
  root.dataset.theme = theme.id;
  root.dataset.mode = theme.mode;
  root.style.colorScheme = theme.mode;
}

export function useTheme(): ThemeController {
  const [state, setState] = useState<ThemeState>(() => loadThemeState());
  const [preview, setPreview] = useState<ThemeDefinition | null>(null);
  const storedTheme = useMemo(() => resolveTheme(state), [state]);
  const theme = preview ?? storedTheme;

  useEffect(() => {
    applyTheme(theme);
    if (preview) return;
    try {
      saveThemeState(state);
    } catch {
      // Storage can be unavailable in hardened/private contexts; applying still works.
    }
  }, [preview, state, theme]);

  const selectTheme = useCallback((themeId: string) => {
    setPreview(null);
    setState((current) => ({ ...current, themeId }));
  }, []);

  const previewCustomTheme = useCallback((input: CustomThemeInput) => {
    setPreview(buildCustomTheme(input));
  }, []);

  const saveCustomTheme = useCallback((input: CustomThemeInput): string | null => {
    const issue = validateCustomTheme(input);
    if (issue) return issue;
    const candidate = buildCustomTheme(input);
    const failing = evaluateThemeContrast(candidate.colors).filter((check) => !check.passes);
    if (failing.length > 0) {
      return "One or more contrasts are too low. Adjust the text, surface, or accent color first.";
    }
    setPreview(null);
    setState({ themeId: "custom", custom: input });
    return null;
  }, []);

  const clearCustomTheme = useCallback(() => {
    setPreview(null);
    setState({ themeId: "obsidian-amethyst" });
  }, []);

  return {
    theme,
    state,
    contrastPasses: evaluateThemeContrast(theme.colors).every((check) => check.passes),
    previewing: preview !== null,
    selectTheme,
    previewCustomTheme,
    saveCustomTheme,
    clearCustomTheme,
  };
}
