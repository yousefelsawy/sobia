import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

import { createDemoBridge } from "../demo/demoBridge";
import type {
  AppInfo,
  ApplySettingsRequest,
  HdrDisplayInfo,
  LaunchLogExcerpt,
  LaunchStatus,
  ResetHdrRequest,
  SettingsSnapshot,
} from "./types";

export interface Bridge {
  readonly mode: "native" | "demo";
  appInfo(): Promise<AppInfo>;
  loadSettings(root: string): Promise<SettingsSnapshot>;
  chooseInstallFolder(): Promise<string | null>;
  applySettings(request: ApplySettingsRequest): Promise<SettingsSnapshot>;
  resetHdrOverrides(request: ResetHdrRequest): Promise<SettingsSnapshot>;
  startLaunch(root: string): Promise<LaunchStatus>;
  launchStatus(): Promise<LaunchStatus>;
  readLaunchLog(root: string): Promise<LaunchLogExcerpt | null>;
  detectHdrDisplay(): Promise<HdrDisplayInfo>;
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
  startLaunch: (root) => invoke<LaunchStatus>("start_launch", { root }),
  launchStatus: () => invoke<LaunchStatus>("launch_status"),
  readLaunchLog: (root) => invoke<LaunchLogExcerpt | null>("read_launch_log", { root }),
  detectHdrDisplay: () => invoke<HdrDisplayInfo>("detect_hdr_display"),
};

export function getDefaultBridge(): Bridge {
  return isTauriRuntime() ? nativeBridge : createDemoBridge();
}
