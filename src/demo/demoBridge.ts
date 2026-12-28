import type { Bridge, BridgeError } from "../lib/bridge";
import type {
  ApplySettingsRequest,
  HdrDisplayInfo,
  HdrSummary,
  JsonValue,
  LaunchLogExcerpt,
  LaunchStatus,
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
  return {
    mode: "demo",
    profilesReadOnly: true,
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
    async applyBuiltinProfile() {
      failure(
        "previewOnly",
        "Profile changes are available in the Sobia desktop app. This browser preview uses synthetic settings.",
      );
    },
    async applyImportedProfile() {
      failure(
        "previewOnly",
        "Profile import is available in the Sobia desktop app. This browser preview uses synthetic settings.",
      );
    },
    async pickProfileFile() {
      failure(
        "previewOnly",
        "Profile import is available in the Sobia desktop app. This browser preview uses synthetic settings.",
      );
    },
    async saveProfileExport() {
      failure(
        "previewOnly",
        "Profile export is available in the Sobia desktop app. This browser preview uses synthetic settings.",
      );
    },
    async startLaunch(root: string): Promise<LaunchStatus> {
      launch.phase = "failed";
      launch.root = root;
      launch.exitCode = null;
      launch.error = "Preview mode never starts a game. Run the desktop app to launch LMB.";
      return clone(launch);
    },
    async closeWhilePlaying() {
      failure("previewOnly", "The browser preview never closes itself.");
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
    async rtxHdrStatus() {
      return {
        available: false,
        detail: "NVIDIA profile controls are available in the desktop app.",
        pendingBackup: false,
      };
    },
    async disableRtxHdr() {
      failure("previewOnly", "NVIDIA profile changes are available in the Sobia desktop app.");
    },
    async disableRtxHdrElevated() {
      failure("previewOnly", "NVIDIA profile changes are available in the Sobia desktop app.");
    },
    async restoreRtxHdr() {
      failure("previewOnly", "NVIDIA profile changes are available in the Sobia desktop app.");
    },
    async restoreRtxHdrElevated() {
      failure("previewOnly", "NVIDIA profile changes are available in the Sobia desktop app.");
    },
    async checkForUpdate() {
      return {
        state: "unavailable" as const,
        reason: {
          code: "previewMode",
          message:
            "This browser preview uses synthetic data and never checks for or installs updates.",
        },
      };
    },
    async downloadUpdate() {
      failure("previewOnly", "Updates are only downloaded by the Sobia desktop app.");
    },
    async installUpdate() {
      failure("previewOnly", "Updates are only installed by the Sobia desktop app.");
    },
    async dlcFixStatus() {
      return {
        sourceRepository: "nevardasilva/lmb-truekeys-bridge",
        releaseTag: "v1.0.0",
        releaseUrl: "https://github.com/nevardasilva/lmb-truekeys-bridge/releases/tag/v1.0.0",
        assetName: "larp_runtime.zip",
        assetSha256: "96888a447233a9974b9b2c278960a0744958547ccf8b9debf934beab5a83d903",
        license: "GPL-3.0-or-later",
        managedDllPath: "C:\\Users\\Demo\\AppData\\Local\\Sobia\\dlc-fix\\v1.0.0\\larp_runtime.dll",
        dllReady: false,
        overridePath: null,
        active: false,
        foreignOverride: false,
      };
    },
    async dlcFixDownloadAndEnable() {
      failure("previewOnly", "The DLC fix is downloaded only by the Sobia desktop app.");
    },
    async dlcFixDisable() {
      failure("previewOnly", "The DLC fix override is changed only by the Sobia desktop app.");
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
