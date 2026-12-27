import { describe, expect, it } from "vitest";

import { contrastRatio, mix, normalizeHex, parseHex, readableInk, rgbToHex } from "./color";
import {
  BUILTIN_THEMES,
  buildCustomTheme,
  defaultCustomTheme,
  deriveThemeColors,
  evaluateThemeContrast,
  validateCustomTheme,
} from "./themes";

describe("color helpers", () => {
  it("parses short and long hex colors", () => {
    expect(parseHex("#aBc")).toEqual([170, 187, 204]);
    expect(parseHex("A98CFB")).toEqual([169, 140, 251]);
    expect(parseHex("#12")).toBeNull();
    expect(parseHex("rgb(1,2,3)")).toBeNull();
  });

  it("normalizes and rejects invalid input", () => {
    expect(normalizeHex("#abc")).toBe("#aabbcc");
    expect(normalizeHex("not-a-color")).toBeNull();
    expect(rgbToHex([255, 0, 16])).toBe("#ff0010");
  });

  it("mixes colors deterministically", () => {
    expect(mix("#000000", "#ffffff", 0)).toBe("#000000");
    expect(mix("#000000", "#ffffff", 1)).toBe("#ffffff");
    expect(mix("#000000", "#ffffff", 0.5)).toBe("#808080");
    expect(() => mix("wat", "#fff", 0.5)).toThrow();
  });

  it("calculates known WCAG contrast pairs", () => {
    expect(contrastRatio("#000000", "#ffffff")).toBeCloseTo(21, 2);
    expect(contrastRatio("#ffffff", "#ffffff")).toBeCloseTo(1, 5);
    expect(readableInk("#000000")).toBe("#fffaff");
    expect(readableInk("#ffffff")).toBe("#100b1c");
  });
});

describe("Sobia themes", () => {
  it.each(BUILTIN_THEMES)("$name meets readable contrast targets", (theme) => {
    const failing = evaluateThemeContrast(theme.colors).filter((check) => !check.passes);
    expect(failing).toEqual([]);
  });

  it("provides a near-black neutral default with a purple accent", () => {
    const theme = BUILTIN_THEMES[0]!;
    expect(theme.id).toBe("obsidian-amethyst");
    expect(theme.mode).toBe("dark");
    expect(theme.colors.canvas).toBe("#090a0f");
    expect(theme.colors.surface).toBe("#12141c");
    expect(theme.colors.accent).toBe("#a98cfb");
  });

  it("derives a complete, readable custom palette", () => {
    const input = defaultCustomTheme();
    expect(validateCustomTheme(input)).toBeNull();
    const colors = deriveThemeColors(input);
    expect(colors.accentInk).toMatch(/^#[0-9a-f]{6}$/);
    expect(colors.raised).not.toBe(colors.surface);
    expect(evaluateThemeContrast(colors).filter((check) => !check.passes)).toEqual([]);
    expect(buildCustomTheme(input).id).toBe("custom");
  });

  it("rejects incomplete or invalid custom themes", () => {
    expect(validateCustomTheme({ ...defaultCustomTheme(), name: " " })).toMatch(/name/i);
    expect(validateCustomTheme({ ...defaultCustomTheme(), accent: "purple" })).toMatch(/accent/i);
    expect(validateCustomTheme({ ...defaultCustomTheme(), baseId: "missing" })).toMatch(/base/i);
  });

  it("keeps semantic status colors readable when a custom palette uses a dark surface", () => {
    const input = {
      ...defaultCustomTheme("paper-lilac"),
      canvas: "#101010",
      surface: "#181818",
      accent: "#7dd3fc",
      text: "#ffffff",
    };
    const colors = deriveThemeColors(input);
    expect(evaluateThemeContrast(colors).filter((check) => !check.passes)).toEqual([]);
    for (const token of [colors.success, colors.warning, colors.danger]) {
      expect(contrastRatio(token, colors.surface)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("reports a status color that cannot carry text on the active surface", () => {
    const colors = {
      ...deriveThemeColors(defaultCustomTheme()),
      surface: "#181818",
      success: "#136b57",
    };
    expect(
      evaluateThemeContrast(colors)
        .filter((check) => !check.passes)
        .map((check) => check.id),
    ).toContain("success-surface");
  });
});
