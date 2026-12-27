export type JsonPrimitive = string | number | boolean | null;
export type JsonValue = JsonPrimitive | JsonValue[] | { [key: string]: JsonValue };

export type SettingKind = "boolean" | "select" | "integer" | "float" | "text" | "readOnly";
export type ApplyWhen = "live" | "frameReset" | "restart" | "nextLaunch";

export interface InstallInfo {
  root: string;
  version: string | null;
  supportedContract: string;
  supported: boolean;
  isLmb: boolean;
  launcherPresent: boolean;
  configPresent: boolean;
  releaseManifestPresent: boolean;
  readOnlyReason: string | null;
}

export interface BaselineInfo {
  presetId: string | null;
  presetName: string;
  summary: string;
}

export interface NoticeView {
  id: string;
  severity: "info" | "warning" | "error" | string;
  title: string;
  message: string;
}

export interface SettingOption {
  value: string;
  label: string;
}

export interface SettingView {
  id: string;
  path: string[];
  label: string;
  description: string;
  kind: SettingKind;
  value: JsonValue;
  baseline: JsonValue;
  modified: boolean;
  editable: boolean;
  unit: string | null;
  min: number | null;
  max: number | null;
  step: number | null;
  options: SettingOption[];
  when: ApplyWhen | null;
  source: string;
  presetOwned: boolean;
}

export interface SettingSection {
  id: string;
  title: string;
  description: string | null;
  settings: SettingView[];
}

export interface SettingsPage {
  id: string;
  title: string;
  subtitle: string;
  icon: string;
  sections: SettingSection[];
}

export interface HdrSummary {
  enabled: boolean;
  tonemap: string;
  tonemapLabel: string;
  peakNits: number;
  hudPaperWhite: number;
  scenePaperWhite: number;
  blackFloor: number;
  hudOverridden: boolean;
  sceneOverridden: boolean;
  blackFloorOverridden: boolean;
  overridesActive: boolean;
  coupledPaperWhite: number | null;
  notes: string[];
}

export interface SettingsSnapshot {
  install: InstallInfo;
  revision: string;
  editable: boolean;
  readOnlyReason: string | null;
  locked: boolean;
  baseline: BaselineInfo;
  pages: SettingsPage[];
  changedCount: number;
  hdr: HdrSummary;
  notices: NoticeView[];
}

export interface SettingChange {
  path: string[];
  value: JsonValue | null;
}

export interface ApplySettingsRequest {
  root: string;
  expectedRevision: string;
  changes: SettingChange[];
}

export interface ResetHdrRequest {
  root: string;
  expectedRevision: string;
}

export interface BuiltinProfileRequest {
  root: string;
  expectedRevision: string;
  profileId: string;
}

export interface ImportedProfileRequest {
  root: string;
  expectedRevision: string;
  contents: string;
}

export interface ProfileImportPreview {
  name: string;
  settingCount: number;
  strippedKeys: string[];
}

export interface ProfileFileSelection extends ProfileImportPreview {
  contents: string;
}

export type LaunchPhase = "idle" | "running" | "exited" | "failed";

export interface LaunchStatus {
  phase: LaunchPhase;
  exitCode: number | null;
  error: string | null;
  root: string | null;
}

export interface LaunchLogExcerpt {
  file: string;
  content: string;
}

export interface AppInfo {
  name: string;
  version: string;
  description: string;
}

export interface HdrDisplayInfo {
  peakNits: number | null;
  maxFullFrameNits: number | null;
  displayName: string;
  hdrActive: boolean;
}

export type ViewId =
  | "overview"
  | "profiles"
  | "graphics"
  | "display"
  | "controls"
  | "hud"
  | "launch"
  | "advanced"
  | "changed"
  | "appearance";

export type SettingMap = Map<string, SettingView>;

export function flattenSettings(snapshot: SettingsSnapshot): SettingView[] {
  return snapshot.pages.flatMap((page) => page.sections.flatMap((section) => section.settings));
}

export function settingByPath(snapshot: SettingsSnapshot, path: string[]): SettingView | undefined {
  const key = path.join("\u0000");
  return flattenSettings(snapshot).find((setting) => setting.path.join("\u0000") === key);
}

export function findPageForSetting(
  snapshot: SettingsSnapshot,
  settingId: string,
): { page: SettingsPage; section: SettingSection; setting: SettingView } | null {
  for (const page of snapshot.pages) {
    for (const section of page.sections) {
      const setting = section.settings.find((candidate) => candidate.id === settingId);
      if (setting) return { page, section, setting };
    }
  }
  return null;
}
