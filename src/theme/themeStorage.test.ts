import { describe, expect, it } from "vitest";

import {
  loadReducedMotion,
  loadThemeState,
  REDUCED_MOTION_STORAGE_KEY,
  saveReducedMotion,
  saveThemeState,
  THEME_STORAGE_KEY,
} from "./themeStorage";
import { defaultCustomTheme, DEFAULT_THEME_ID } from "./themes";

function memoryStorage() {
  const values = new Map<string, string>();
  return {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => void values.set(key, value),
    removeItem: (key: string) => void values.delete(key),
    values,
  };
}

describe("theme storage", () => {
  it("falls back cleanly for empty or malformed data", () => {
    const storage = memoryStorage();
    expect(loadThemeState(storage)).toEqual({ themeId: DEFAULT_THEME_ID });
    storage.setItem(THEME_STORAGE_KEY, "{not json");
    expect(loadThemeState(storage)).toEqual({ themeId: DEFAULT_THEME_ID });
    storage.setItem(THEME_STORAGE_KEY, JSON.stringify({ themeId: 42 }));
    expect(loadThemeState(storage)).toEqual({ themeId: DEFAULT_THEME_ID });
  });

  it("round-trips a chosen theme and valid custom colors", () => {
    const storage = memoryStorage();
    const state = { themeId: "custom", custom: defaultCustomTheme("midnight-iris") };
    saveThemeState(state, storage);
    expect(loadThemeState(storage)).toEqual(state);
  });

  it("stores reduced-motion choices including system default", () => {
    const storage = memoryStorage();
    expect(loadReducedMotion(storage)).toBeNull();
    saveReducedMotion(true, storage);
    expect(loadReducedMotion(storage)).toBe(true);
    saveReducedMotion(null, storage);
    expect(storage.getItem(REDUCED_MOTION_STORAGE_KEY)).toBeNull();
  });
});
