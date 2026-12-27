import { DEFAULT_THEME_ID, type ThemeState } from "./themes";

export const THEME_STORAGE_KEY = "sobia.theme.v1";
export const REDUCED_MOTION_STORAGE_KEY = "sobia.reduceMotion.v1";

export function loadThemeState(
  storage: Pick<Storage, "getItem"> = window.localStorage,
): ThemeState {
  try {
    const raw = storage.getItem(THEME_STORAGE_KEY);
    if (!raw) return { themeId: DEFAULT_THEME_ID };
    const parsed: unknown = JSON.parse(raw);
    if (!isRecord(parsed) || typeof parsed.themeId !== "string") {
      return { themeId: DEFAULT_THEME_ID };
    }
    return {
      themeId: parsed.themeId,
      ...(isCustomThemeInput(parsed.custom) ? { custom: parsed.custom } : {}),
    };
  } catch {
    return { themeId: DEFAULT_THEME_ID };
  }
}

export function saveThemeState(
  state: ThemeState,
  storage: Pick<Storage, "setItem"> = window.localStorage,
): void {
  storage.setItem(THEME_STORAGE_KEY, JSON.stringify(state));
}

export function loadReducedMotion(
  storage: Pick<Storage, "getItem"> = window.localStorage,
): boolean | null {
  try {
    const value = storage.getItem(REDUCED_MOTION_STORAGE_KEY);
    return value === "true" ? true : value === "false" ? false : null;
  } catch {
    return null;
  }
}

export function saveReducedMotion(
  value: boolean | null,
  storage: Pick<Storage, "setItem" | "removeItem"> = window.localStorage,
): void {
  if (value === null) {
    storage.removeItem(REDUCED_MOTION_STORAGE_KEY);
  } else {
    storage.setItem(REDUCED_MOTION_STORAGE_KEY, String(value));
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isCustomThemeInput(value: unknown): value is NonNullable<ThemeState["custom"]> {
  if (!isRecord(value)) return false;
  return ["name", "baseId", "canvas", "surface", "accent", "text"].every(
    (key) => typeof value[key] === "string",
  );
}
