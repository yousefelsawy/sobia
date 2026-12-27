import type { Bridge, BridgeError } from "../lib/bridge";
import { BUILTIN_PROFILE_DEFINITIONS } from "../lib/profiles";
import type {
  ApplySettingsRequest,
  BuiltinProfileRequest,
  HdrDisplayInfo,
  HdrSummary,
  ImportedProfileRequest,
  JsonValue,
  LaunchLogExcerpt,
  LaunchStatus,
  ProfileFileSelection,
  ResetHdrRequest,
  SettingChange,
  SettingView,
  SettingsSnapshot,
} from "../lib/types";
import snapshotJson from "./snapshot.json";

const INITIAL = snapshotJson as unknown as SettingsSnapshot;
const clone = <T>(value: T): T => structuredClone(value);

let current: SettingsSnapshot = clone(INITIAL);
let revisionCounter = 0;
const launch: LaunchStatus = { phase: "idle", exitCode: null, error: null, root: null };

function failure(code: string, message: string): never {
  const error: BridgeError = { code, message };
  throw error;
}

function byId(snapshot: SettingsSnapshot, id: string): SettingView {
  const found = snapshot.pages
    .flatMap((page) => page.sections)
    .flatMap((section) => section.settings)
    .find((setting) => setting.id === id);
  if (!found) failure("unknownSetting", `The demo has no setting called ${id}.`);
  return found;
}

function valuesMatch(left: JsonValue, right: JsonValue): boolean {
  if (left === null || right === null) return left === right;
  if (typeof left === "number" && typeof right === "number") {
    return Math.abs(left - right) < 1e-9;
  }
  if (typeof left === "string" && typeof right === "string") {
    return left.toLowerCase() === right.toLowerCase();
  }
  return left === right;
}

function deriveHdr(snapshot: SettingsSnapshot): HdrSummary {
  const enabled = byId(snapshot, "display.hdr").value === true;
  const tonemapSetting = byId(snapshot, "display.hdr_tonemap");
  const tonemap = String(tonemapSetting.value ?? "vanilla");
  const tonemapLabel =
    tonemapSetting.options.find((option) => option.value === tonemap)?.label ?? tonemap;
  const peakNits = Number(byId(snapshot, "display.hdr_peak_nits").value ?? 0);
  const hud = byId(snapshot, "hdr.hud-paper-white");
  const scene = byId(snapshot, "hdr.scene-paper-white");
  const floor = byId(snapshot, "hdr.black-floor");
  const hudPaperWhite = Number(hud.value ?? 203);
  const scenePaperWhite = Number(scene.value ?? 203);
  const blackFloor = Number(floor.value ?? 0);
  const hudOverridden = hud.modified;
  const sceneOverridden = scene.modified;
  const blackFloorOverridden = floor.modified;
  const overridesActive = hudOverridden || sceneOverridden || blackFloorOverridden;
  const notes: string[] = [];
  if (!enabled) {
    notes.push("HDR output is currently off. These controls will matter after you enable HDR.");
  }
  notes.push(
    overridesActive
      ? `Startup overrides are active: HUD ${hudPaperWhite} nits, scene ${scenePaperWhite} nits, black floor ${blackFloor.toFixed(3)}. LMB reads these at the next launch.`
      : `No HDR startup overrides are set. LMB falls back to HUD ${hudPaperWhite} nits and scene ${scenePaperWhite} nits; Sobia uses explicit startup overrides when you edit them.`,
  );
  notes.push(
    "Changing HDR Paper White in F10 can recouple HUD and scene for that session; Sobia's pinned startup values are restored at the next launch.",
  );
  return {
    enabled,
    tonemap,
    tonemapLabel,
    peakNits: Number.isFinite(peakNits) ? peakNits : 0,
    hudPaperWhite,
    scenePaperWhite,
    blackFloor,
    hudOverridden,
    sceneOverridden,
    blackFloorOverridden,
    overridesActive,
    coupledPaperWhite: null,
    notes,
  };
}

function applyDemoChanges(changes: SettingChange[]): SettingsSnapshot {
  if (changes.length === 0) failure("noChanges", "No changes were supplied.");
  const next = clone(current);
  const seen = new Set<string>();
  for (const change of changes) {
    const key = change.path.join("\u0000");
    if (seen.has(key)) failure("duplicateChange", `Duplicate change for ${change.path.join(".")}.`);
    seen.add(key);
    const setting = next.pages
      .flatMap((page) => page.sections)
      .flatMap((section) => section.settings)
      .find((candidate) => candidate.path.join("\u0000") === key);
    if (!setting)
      failure("unknownSetting", `Sobia has no demo setting at ${change.path.join(".")}.`);
    if (!setting.editable) failure("readOnly", `${setting.label} is read-only in this fixture.`);
    setting.value = change.value === null ? setting.baseline : change.value;
  }
  for (const page of next.pages) {
    for (const section of page.sections) {
      for (const setting of section.settings) {
        if (setting.kind !== "readOnly") {
          setting.modified = !valuesMatch(setting.value, setting.baseline);
        }
      }
    }
  }
  next.changedCount = next.pages
    .flatMap((page) => page.sections)
    .flatMap((section) => section.settings)
    .filter((setting) => setting.modified).length;
  next.hdr = deriveHdr(next);
  revisionCounter += 1;
  next.revision = `demo-${revisionCounter}`;
  current = next;
  return clone(current);
}

export function createDemoBridge(): Bridge {
  const exportDemoProfile = (): ProfileFileSelection => {
    const name = "ps5_pro modified";
    const lines = [
      "# Synthetic browser-preview profile. Real exports come from the desktop app.",
      "[meta]",
      `name = "${name}"`,
      "",
      "[graphics]",
    ];
    for (const setting of current.pages
      .find((page) => page.id === "graphics")
      ?.sections.flatMap((section) => section.settings) ?? []) {
      if (
        setting.kind === "select" ||
        setting.kind === "boolean" ||
        setting.kind === "integer" ||
        setting.kind === "float"
      ) {
        lines.push(`${setting.path[1]} = ${JSON.stringify(setting.value)}`);
      }
    }
    return {
      name,
      settingCount: lines.length - 6,
      strippedKeys: [],
      contents: lines.join("\n"),
    };
  };

  return {
    mode: "demo",
    async appInfo() {
      return {
        name: "Sobia",
        version: "0.1.0-demo",
        description: "Browser preview using synthetic LMB settings.",
      };
    },
    async loadSettings() {
      return clone(current);
    },
    async chooseInstallFolder() {
      return current.install.root;
    },
    async applySettings(request: ApplySettingsRequest) {
      if (request.expectedRevision !== current.revision) {
        failure(
          "staleRevision",
          "The demo settings changed elsewhere. Reload before trying again.",
        );
      }
      return applyDemoChanges(request.changes);
    },
    async resetHdrOverrides(request: ResetHdrRequest) {
      if (request.expectedRevision !== current.revision) {
        failure(
          "staleRevision",
          "The demo settings changed elsewhere. Reload before trying again.",
        );
      }
      const changes: SettingChange[] = [];
      for (const id of ["hdr.hud-paper-white", "hdr.scene-paper-white", "hdr.black-floor"]) {
        const setting = byId(current, id);
        if (setting.modified) changes.push({ path: setting.path, value: null });
      }
      if (changes.length === 0) return clone(current);
      return applyDemoChanges(changes);
    },
    async applyBuiltinProfile(request: BuiltinProfileRequest) {
      if (request.expectedRevision !== current.revision) {
        failure(
          "staleRevision",
          "The demo settings changed elsewhere. Reload before trying again.",
        );
      }
      const profile = BUILTIN_PROFILE_DEFINITIONS.find(
        (candidate) => candidate.id === request.profileId,
      );
      if (!profile)
        failure("profileNotFound", `The demo has no profile called ${request.profileId}.`);
      const next = clone(current);
      next.baseline = {
        presetId: profile.id,
        presetName: profile.name,
        summary: `${profile.name} preset + LMB 0.9.1 defaults`,
      };
      revisionCounter += 1;
      next.revision = `demo-${revisionCounter}`;
      current = next;
      return clone(current);
    },
    async applyImportedProfile(request: ImportedProfileRequest) {
      if (request.expectedRevision !== current.revision) {
        failure(
          "staleRevision",
          "The demo settings changed elsewhere. Reload before trying again.",
        );
      }
      const name = /name\s*=\s*"([^"]+)"/.exec(request.contents)?.[1]?.trim();
      if (!request.contents.includes("[") || !name) {
        failure("invalidProfile", "This is not a usable profile in the synthetic browser preview.");
      }
      const next = clone(current);
      next.baseline = {
        presetId: null,
        presetName: "LMB defaults",
        summary: `Imported profile “${name}” + LMB 0.9.1 defaults`,
      };
      revisionCounter += 1;
      next.revision = `demo-${revisionCounter}`;
      current = next;
      return clone(current);
    },
    async pickProfileFile() {
      return exportDemoProfile();
    },
    async saveProfileExport() {
      return exportDemoProfile().contents.includes("[meta]") ? "ps5-pro-modified.toml" : null;
    },
    async startLaunch(root: string): Promise<LaunchStatus> {
      launch.phase = "failed";
      launch.root = root;
      launch.exitCode = null;
      launch.error = "Preview mode never starts a game. Run the desktop app to launch LMB.";
      return clone(launch);
    },
    async launchStatus(): Promise<LaunchStatus> {
      return clone(launch);
    },
    async readLaunchLog(): Promise<LaunchLogExcerpt | null> {
      return null;
    },
    async detectHdrDisplay(): Promise<HdrDisplayInfo> {
      return {
        peakNits: 1532,
        maxFullFrameNits: 1532,
        displayName: "Synthetic HDR preview",
        hdrActive: true,
      };
    },
  };
}

/** Test helper: reset the module-level demo session. */
export function resetDemoSession(): void {
  current = clone(INITIAL);
  revisionCounter = 0;
  launch.phase = "idle";
  launch.root = null;
  launch.exitCode = null;
  launch.error = null;
}
