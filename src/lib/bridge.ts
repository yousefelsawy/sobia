import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

import { createDemoBridge } from "../demo/demoBridge";
import type {
  AppInfo,
  ApplySettingsRequest,
  BuiltinProfileRequest,
  DlcFixOutcome,
  DlcFixStatus,
  HdrDisplayInfo,
  ImportedProfileRequest,
  LaunchLogExcerpt,
  LaunchStatus,
  ProfileFileSelection,
  ResetHdrRequest,
  RtxHdrView,
  SettingsSnapshot,
  StagedUpdate,
  UpdateCandidate,
  UpdateStatus,
} from "./types";

export interface Bridge {
  readonly mode: "native" | "demo";
  /** Synthetic browser previews show profile cards but cannot mutate real profiles. */
  readonly profilesReadOnly?: boolean;
  appInfo(): Promise<AppInfo>;
  loadSettings(root: string): Promise<SettingsSnapshot>;
  chooseInstallFolder(): Promise<string | null>;
  applySettings(request: ApplySettingsRequest): Promise<SettingsSnapshot>;
  resetHdrOverrides(request: ResetHdrRequest): Promise<SettingsSnapshot>;
  applyBuiltinProfile(request: BuiltinProfileRequest): Promise<SettingsSnapshot>;
  applyImportedProfile(request: ImportedProfileRequest): Promise<SettingsSnapshot>;
  pickProfileFile(): Promise<ProfileFileSelection | null>;
  saveProfileExport(root: string): Promise<string | null>;
  startLaunch(root: string): Promise<LaunchStatus>;
  closeWhilePlaying(): Promise<void>;
  launchStatus(): Promise<LaunchStatus>;
  readLaunchLog(root: string): Promise<LaunchLogExcerpt | null>;
  detectHdrDisplay(): Promise<HdrDisplayInfo>;
  rtxHdrStatus(root: string): Promise<RtxHdrView>;
  disableRtxHdr(root: string): Promise<RtxHdrView>;
  disableRtxHdrElevated(root: string): Promise<RtxHdrView>;
  restoreRtxHdr(root: string): Promise<RtxHdrView>;
  restoreRtxHdrElevated(root: string): Promise<RtxHdrView>;
  checkForUpdate(): Promise<UpdateStatus>;
  downloadUpdate(candidate: UpdateCandidate): Promise<StagedUpdate>;
  installUpdate(candidate: UpdateCandidate): Promise<void>;
  dlcFixStatus(root: string): Promise<DlcFixStatus>;
  dlcFixDownloadAndEnable(root: string, expectedRevision: string): Promise<DlcFixOutcome>;
  dlcFixDisable(root: string, expectedRevision: string): Promise<DlcFixOutcome>;
}

export interface BridgeError {
  code: string;
  message: string;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function errorCode(error: unknown): string | null {
  if (typeof error === "object" && error !== null && "code" in error) {
    const code = (error as { code?: unknown }).code;
    return typeof code === "string" ? code : null;
  }
  return null;
}

export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (typeof error === "object" && error !== null && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string") return message;
  }
  return "Something went wrong. Try again.";
}

const nativeBridge: Bridge = {
  mode: "native",
  appInfo: () => invoke<AppInfo>("app_info"),
  loadSettings: (root) => invoke<SettingsSnapshot>("load_settings", { root }),
  async chooseInstallFolder() {
    const selected = await open({
      title: "Choose your prepared LMB folder",
      directory: true,
      multiple: false,
    });
    return typeof selected === "string" ? selected : null;
  },
  applySettings: (request: ApplySettingsRequest) =>
    invoke<SettingsSnapshot>("apply_settings", { request }),
  resetHdrOverrides: (request: ResetHdrRequest) =>
    invoke<SettingsSnapshot>("reset_hdr_overrides", { request }),
  applyBuiltinProfile: (request: BuiltinProfileRequest) =>
    invoke<SettingsSnapshot>("apply_builtin_profile", { request }),
  applyImportedProfile: (request: ImportedProfileRequest) =>
    invoke<SettingsSnapshot>("apply_imported_profile", { request }),
  pickProfileFile: () => invoke<ProfileFileSelection | null>("pick_profile_file"),
  saveProfileExport: (root) => invoke<string | null>("save_profile_export", { root }),
  startLaunch: (root) => invoke<LaunchStatus>("start_launch", { root }),
  closeWhilePlaying: () => invoke<void>("close_while_playing"),
  launchStatus: () => invoke<LaunchStatus>("launch_status"),
  readLaunchLog: (root) => invoke<LaunchLogExcerpt | null>("read_launch_log", { root }),
  detectHdrDisplay: () => invoke<HdrDisplayInfo>("detect_hdr_display"),
  rtxHdrStatus: (root) => invoke<RtxHdrView>("rtx_hdr_status", { root }),
  disableRtxHdr: (root) => invoke<RtxHdrView>("rtx_hdr_disable", { root }),
  disableRtxHdrElevated: (root) => invoke<RtxHdrView>("rtx_hdr_disable_elevated", { root }),
  restoreRtxHdr: (root) => invoke<RtxHdrView>("rtx_hdr_restore", { root }),
  restoreRtxHdrElevated: (root) => invoke<RtxHdrView>("rtx_hdr_restore_elevated", { root }),
  checkForUpdate: () => invoke<UpdateStatus>("check_for_update"),
  downloadUpdate: (candidate) => invoke<StagedUpdate>("download_update", { candidate }),
  installUpdate: (candidate) => invoke<void>("install_update", { candidate }),
  dlcFixStatus: (root) => invoke<DlcFixStatus>("dlc_fix_status", { root }),
  dlcFixDownloadAndEnable: (root, expectedRevision) =>
    invoke<DlcFixOutcome>("dlc_fix_download_and_enable", { root, expectedRevision }),
  dlcFixDisable: (root, expectedRevision) =>
    invoke<DlcFixOutcome>("dlc_fix_disable", { root, expectedRevision }),
};

export function getDefaultBridge(): Bridge {
  return isTauriRuntime() ? nativeBridge : createDemoBridge();
}
