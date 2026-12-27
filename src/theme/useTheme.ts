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
  selectTheme: (themeId: string) => void;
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
  const theme = useMemo(() => resolveTheme(state), [state]);

  useEffect(() => {
    applyTheme(theme);
    try {
      saveThemeState(state);
    } catch {
      // Storage may be unavailable in private/headless contexts; the applied theme still works.
    }
  }, [state, theme]);

  const selectTheme = useCallback((themeId: string) => {
    setState((current) => ({ ...current, themeId }));
  }, []);

  const saveCustomTheme = useCallback((input: CustomThemeInput): string | null => {
    const issue = validateCustomTheme(input);
    if (issue) return issue;
    const candidate = buildCustomTheme(input);
    const failing = evaluateThemeContrast(candidate.colors).filter(
      (check) =>
        !check.passes && ["secondary-surface", "muted-surface", "ink-accent"].includes(check.id),
    );
    if (failing.length > 0) {
      return "One or more text contrasts are too low. Adjust the text or surface color first.";
    }
    setState({ themeId: "custom", custom: input });
    return null;
  }, []);

  const clearCustomTheme = useCallback(() => {
    setState({ themeId: "obsidian-amethyst" });
  }, []);

  return {
    theme,
    state,
    contrastPasses: evaluateThemeContrast(theme.colors).every((check) => check.passes),
    selectTheme,
    saveCustomTheme,
    clearCustomTheme,
  };
}
