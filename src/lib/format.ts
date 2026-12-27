import type { JsonValue, SettingView } from "./types";

export function formatNumber(value: number): string {
  if (!Number.isFinite(value)) return "Invalid";
  if (Number.isInteger(value)) return value.toLocaleString("en-US");
  return value.toLocaleString("en-US", { maximumFractionDigits: 3 });
}

export function displayValue(setting: SettingView, value: JsonValue = setting.value): string {
  if (setting.kind === "readOnly") return "Preserved";
  if (value === null) return "Engine default";

  switch (setting.kind) {
    case "boolean":
      return value ? "On" : "Off";
    case "select": {
      const text = String(value);
      const match = setting.options.find(
        (option) => option.value.toLowerCase() === text.toLowerCase(),
      );
      return match?.label ?? "Unlisted saved value";
    }
    case "integer":
    case "float": {
      const numeric = typeof value === "number" ? value : Number(value);
      if (!Number.isFinite(numeric)) return "Invalid";
      if (setting.id === "hdr.black-floor") return numeric.toFixed(3);
      const text = Number.isInteger(numeric) ? formatNumber(numeric) : formatNumber(numeric);
      return setting.unit ? `${text} ${setting.unit}` : text;
    }
    case "text":
      return typeof value === "string" && value.trim() ? value : "Empty";
  }
}

export function formatCurrentValue(setting: SettingView): string {
  return displayValue(setting, setting.value);
}

export function formatBaselineValue(setting: SettingView): string {
  return displayValue(setting, setting.baseline);
}

export function formatModified(setting: SettingView): string {
  return `${formatCurrentValue(setting)} ← ${formatBaselineValue(setting)}`;
}

export const WHEN_LABELS: Record<string, string> = {
  live: "Live-friendly",
  frameReset: "Reload or restart to apply",
  restart: "Restart to apply",
  nextLaunch: "Applied at next launch",
};

export function whenLabel(setting: SettingView): string | null {
  return setting.when ? (WHEN_LABELS[setting.when] ?? null) : null;
}

export function shortPath(path: string): string {
  if (path.length <= 44) return path;
  return `${path.slice(0, 18)}…${path.slice(-22)}`;
}

export function numericValue(value: JsonValue): number | null {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  return null;
}

export function sectionHasChanges(settings: SettingView[]): boolean {
  return settings.some((setting) => setting.modified);
}

export function settingSearchText(setting: SettingView): string {
  return [setting.label, setting.description, setting.id, setting.source].join(" ").toLowerCase();
}
