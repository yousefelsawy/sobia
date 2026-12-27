export type Rgb = readonly [number, number, number];

const HEX_PATTERN = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i;

/** Parse #rgb or #rrggbb. Returns null for anything else so UI input can reject it. */
export function parseHex(value: string): Rgb | null {
  const match = HEX_PATTERN.exec(value.trim());
  if (!match) return null;
  const hex = match[1];
  if (!hex) return null;
  const expanded =
    hex.length === 3 ? [...hex].map((character) => character + character).join("") : hex;
  return [
    Number.parseInt(expanded.slice(0, 2), 16),
    Number.parseInt(expanded.slice(2, 4), 16),
    Number.parseInt(expanded.slice(4, 6), 16),
  ];
}

export function isHexColor(value: string): boolean {
  return parseHex(value) !== null;
}

export function rgbToHex(rgb: Rgb): string {
  const channel = (value: number) =>
    Math.round(Math.min(255, Math.max(0, value)))
      .toString(16)
      .padStart(2, "0");
  return `#${channel(rgb[0])}${channel(rgb[1])}${channel(rgb[2])}`;
}

export function normalizeHex(value: string): string | null {
  const rgb = parseHex(value);
  return rgb ? rgbToHex(rgb) : null;
}

/** Mix two colors. weight is the amount of the second color (0..1). */
export function mix(first: string, second: string, weight: number): string {
  const a = parseHex(first);
  const b = parseHex(second);
  if (!a || !b) throw new Error(`Cannot mix invalid colors: ${first}, ${second}`);
  const amount = Math.min(1, Math.max(0, weight));
  return rgbToHex([
    a[0] + (b[0] - a[0]) * amount,
    a[1] + (b[1] - a[1]) * amount,
    a[2] + (b[2] - a[2]) * amount,
  ]);
}

function linearChannel(channel: number): number {
  const srgb = channel / 255;
  return srgb <= 0.04045 ? srgb / 12.92 : ((srgb + 0.055) / 1.055) ** 2.4;
}

export function relativeLuminance(value: string): number {
  const rgb = parseHex(value);
  if (!rgb) throw new Error(`Invalid color: ${value}`);
  return (
    0.2126 * linearChannel(rgb[0]) + 0.7152 * linearChannel(rgb[1]) + 0.0722 * linearChannel(rgb[2])
  );
}

/** WCAG 2.x contrast ratio between two opaque colors. */
export function contrastRatio(first: string, second: string): number {
  const a = relativeLuminance(first);
  const b = relativeLuminance(second);
  const lighter = Math.max(a, b);
  const darker = Math.min(a, b);
  return (lighter + 0.05) / (darker + 0.05);
}

export function readableInk(background: string): string {
  const light = "#fffaff";
  const dark = "#100b1c";
  return contrastRatio(light, background) >= contrastRatio(dark, background) ? light : dark;
}
