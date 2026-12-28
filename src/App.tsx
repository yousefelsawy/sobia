import { CheckCircle2, CircleAlert, Info, LoaderCircle, Undo2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { AppearancePage } from "./components/AppearancePage";
import { ChangedPage } from "./components/ChangedPage";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { InsightPanel } from "./components/InsightPanel";
import { LaunchFailure } from "./components/LaunchFailure";
import { OverviewPage } from "./components/OverviewPage";
import { PlayBar } from "./components/PlayBar";
import { ProfilesPage } from "./components/ProfilesPage";
import { SearchPalette } from "./components/SearchPalette";
import { SettingsPageView, type FocusRequest } from "./components/SettingsPageView";
import { TopBar } from "./components/TopBar";
import { UpdateDialog } from "./components/UpdateDialog";
import { WelcomeScreen } from "./components/WelcomeScreen";
import { errorCode, errorMessage, getDefaultBridge, type Bridge } from "./lib/bridge";
import { BUILTIN_PROFILE_DEFINITIONS } from "./lib/profiles";
import { useAppZoom } from "./lib/useAppZoom";
import { settingByPath, withoutHudBrightnessControl } from "./lib/types";
import type {
  HdrDisplayInfo,
  DlcFixOutcome,
  JsonValue,
  LaunchLogExcerpt,
  LaunchStatus,
  ProfileFileSelection,
  SettingChange,
  SettingsSnapshot,
  SettingView,
  ViewId,
} from "./lib/types";
import { loadReducedMotion, saveReducedMotion } from "./theme/themeStorage";
import { useTheme } from "./theme/useTheme";
import "./styles/app.css";

const INSTALL_STORAGE_KEY = "sobia.install.v1";
const DETAIL_STORAGE_KEY = "sobia.detail-level.v1";
const AUTO_CLOSE_STORAGE_KEY = "sobia.closeOnLaunch.v1";
const AUTO_CLOSE_GRACE_MS = 1600;
const defaultBridge = getDefaultBridge();
const IDLE_LAUNCH: LaunchStatus = {
  phase: "idle",
  exitCode: null,
  error: null,
  root: null,
};

interface ToastState {
  id: number;
  tone: "success" | "error" | "info";
  message: string;
  undo?: SettingChange[];
}

interface ConfirmState {
  eyebrow?: string;
  title: string;
  message: string;
  confirmLabel: string;
  onConfirm: () => void;
}

interface AppProps {
  bridge?: Bridge;
}

function rememberedInstall(): string | null {
  try {
    return window.localStorage.getItem(INSTALL_STORAGE_KEY);
  } catch {
    return null;
  }
}

function rememberInstall(root: string): void {
  try {
    window.localStorage.setItem(INSTALL_STORAGE_KEY, root);
  } catch {
    // A missing preference is harmless; the folder picker is still available.
  }
}

function loadShowAllSettings(): boolean {
  try {
    return window.localStorage.getItem(DETAIL_STORAGE_KEY) === "all";
  } catch {
    return false;
  }
}

function loadAutoCloseOnLaunch(): boolean {
  try {
    return window.localStorage.getItem(AUTO_CLOSE_STORAGE_KEY) !== "false";
  } catch {
    return true;
  }
}

function changesFor(settings: SettingView[]): SettingChange[] {
  return settings.map((setting) => ({
    path: setting.path,
    // Removing an HDR override returns control to LMB's own fallback rather
    // than pinning a duplicate override at the baseline value.
    value: setting.id.startsWith("hdr.") || setting.baseline === null ? null : setting.baseline,
  }));
}

function previousValues(snapshot: SettingsSnapshot, changes: SettingChange[]): SettingChange[] {
  return changes.map((change) => {
    const previous = settingByPath(snapshot, change.path);
    return { path: change.path, value: previous?.value ?? null };
  });
}

function conservativeRunningLaunch(root: string | null): LaunchStatus {
  // When the backend says a launch is active but a status read fails, stay
  // locked and let the watcher retry rather than claiming a terminal state.
  return { phase: "running", exitCode: null, error: null, root };
}

function settingIdFromPath(path: string[]): string | null {
  if (path.length !== 2) return path.join(".");
  const [section, key] = path;
  if (section === "overrides") {
    const hdrIds: Record<string, string> = {
      LARP_HDR_PAPER_WHITE: "hdr.hud-paper-white",
      LARP_HDR_GAME_NITS: "hdr.scene-paper-white",
      LARP_HDR_FLARE: "hdr.black-floor",
    };
    const mapped = hdrIds[key!.trim().toUpperCase()];
    if (mapped) return mapped;
  }
  return `${section}.${key}`;
}

export default function App({ bridge = defaultBridge }: AppProps) {
  const theme = useTheme();
  const appZoom = useAppZoom();
  const [showAllSettings, setShowAllSettings] = useState(loadShowAllSettings);
  const [reducedMotion, setReducedMotionState] = useState<boolean | null>(() =>
    loadReducedMotion(),
  );
  const [bootStatus, setBootStatus] = useState<"booting" | "welcome" | "ready">("booting");
  const [welcomeError, setWelcomeError] = useState<string | null>(null);
  const [rawSnapshot, setSnapshot] = useState<SettingsSnapshot | null>(null);
  const snapshot = useMemo(
    () => (rawSnapshot ? withoutHudBrightnessControl(rawSnapshot) : null),
    [rawSnapshot],
  );
  const [view, setView] = useState<ViewId>("overview");
  const [activeSettingId, setActiveSettingId] = useState<string | null>(null);
  const [focusRequest, setFocusRequest] = useState<FocusRequest | null>(null);
  const [busy, setBusy] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [updatesOpen, setUpdatesOpen] = useState(false);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [toastHovered, setToastHovered] = useState(false);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const [launch, setLaunch] = useState<LaunchStatus>(IDLE_LAUNCH);
  const [autoCloseOnLaunch, setAutoCloseState] = useState(loadAutoCloseOnLaunch);
  const [autoCloseArmed, setAutoCloseArmed] = useState(false);
  const [launchStarting, setLaunchStarting] = useState(false);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const [launchLog, setLaunchLog] = useState<LaunchLogExcerpt | null>(null);
  const [launchLogLoading, setLaunchLogLoading] = useState(false);
  const [profileWorking, setProfileWorking] = useState<string | null>(null);
  const [displayPeak, setDisplayPeak] = useState<HdrDisplayInfo | null>(null);
  const [detectingPeak, setDetectingPeak] = useState(false);
  const [peakError, setPeakError] = useState<string | null>(null);
  const autoPeakAttempted = useRef(false);
  const launching = launch.phase === "running" || launchStarting;
  const toastCounter = useRef(0);
  const contentRef = useRef<HTMLElement>(null);
  const focusAfterBusy = useRef<HTMLElement | null>(null);
  const focusFallbackSetting = useRef<string | null>(null);

  const notify = useCallback(
    (tone: ToastState["tone"], message: string, undo?: SettingChange[]) => {
      toastCounter.current += 1;
      setToast({ id: toastCounter.current, tone, message, undo });
      setToastHovered(false);
    },
    [],
  );

  const rememberProfileFocus = () => {
    focusAfterBusy.current = document.querySelector<HTMLElement>(".profiles-page .profiles-import");
    focusFallbackSetting.current = null;
  };

  const setReducedMotion = (value: boolean | null) => {
    setReducedMotionState(value);
    try {
      saveReducedMotion(value);
    } catch {
      // The in-memory preference still works for this session.
    }
  };

  const setAutoCloseOnLaunch = (value: boolean) => {
    setAutoCloseState(value);
    try {
      window.localStorage.setItem(AUTO_CLOSE_STORAGE_KEY, String(value));
    } catch {
      // The in-memory preference still works for this session.
    }
  };

  useEffect(() => {
    const root = document.documentElement;
    if (reducedMotion === null) delete root.dataset.reducedMotion;
    else root.dataset.reducedMotion = String(reducedMotion);
  }, [reducedMotion]);

  useEffect(() => {
    try {
      window.localStorage.setItem(DETAIL_STORAGE_KEY, showAllSettings ? "all" : "essentials");
    } catch {
      // The App-level choice still lasts across pages for this session.
    }
  }, [showAllSettings]);

  useEffect(() => {
    if (
      !autoCloseOnLaunch ||
      !autoCloseArmed ||
      launch.phase !== "running" ||
      bridge.mode === "demo"
    ) {
      return;
    }
    // Stay present through the immediate-failure window. A healthy LMB launch
    // keeps the manager in "running"; failures/exits cancel this effect before
    // the timer fires, and the backend re-checks the live status before closing.
    const timer = window.setTimeout(() => {
      void bridge.closeWhilePlaying().catch((reason: unknown) => {
        setAutoCloseArmed(false);
        notify("info", errorMessage(reason));
      });
    }, AUTO_CLOSE_GRACE_MS);
    return () => window.clearTimeout(timer);
  }, [autoCloseOnLaunch, autoCloseArmed, launch.phase, bridge, notify]);

  useEffect(() => {
    if (busy) return;
    const target = focusAfterBusy.current;
    const fallbackId = focusFallbackSetting.current;
    focusAfterBusy.current = null;
    focusFallbackSetting.current = null;
    if (target?.isConnected && !target.matches(":disabled")) {
      target.focus({ preventScroll: true });
      return;
    }
    const row = fallbackId
      ? document.querySelector<HTMLElement>(`[data-setting-id="${CSS.escape(fallbackId)}"]`)
      : null;
    const controls = row
      ? Array.from(
          row.querySelectorAll<HTMLElement>(
            "input:not([disabled]), select:not([disabled]), textarea:not([disabled]), button:not([disabled])",
          ),
        )
      : [];
    const control = controls.find((item) => item.matches("input, select, textarea")) ?? controls[0];
    if (control) {
      control.focus({ preventScroll: true });
      return;
    }
    const fallback = contentRef.current;
    if (fallback) {
      fallback.tabIndex = -1;
      fallback.focus({ preventScroll: true });
    }
  }, [busy]);

  // A live theme preview belongs to the Appearance studio. Leaving the page
  // restores the saved theme instead of leaking an unsaved draft elsewhere.
  const themePreviewing = theme.previewing;
  const storedThemeId = theme.state.themeId;
  const selectStoredTheme = theme.selectTheme;
  useEffect(() => {
    if (view !== "appearance" && themePreviewing) selectStoredTheme(storedThemeId);
  }, [selectStoredTheme, storedThemeId, themePreviewing, view]);

  useEffect(() => {
    let cancelled = false;
    async function boot() {
      if (bridge.mode === "demo") {
        try {
          const next = await bridge.loadSettings("");
          if (cancelled) return;
          setSnapshot(next);
          setBootStatus("ready");
        } catch (error) {
          if (cancelled) return;
          setWelcomeError(errorMessage(error));
          setBootStatus("welcome");
        }
        return;
      }
      const savedRoot = rememberedInstall();
      if (!savedRoot) {
        try {
          const previousLaunch = await bridge.launchStatus();
          if (cancelled) return;
          if (previousLaunch.phase === "running" && previousLaunch.root) {
            setLaunch(previousLaunch);
            const next = await bridge.loadSettings(previousLaunch.root);
            if (cancelled) return;
            setSnapshot(next);
            setBootStatus("ready");
            return;
          }
        } catch {
          // Without a remembered install there is no safe settings root to
          // show; stay on welcome and let the backend write gate protect it.
        }
        if (cancelled) return;
        setBootStatus("welcome");
        return;
      }
      const statusPromise = bridge
        .launchStatus()
        .then((status) => ({ ok: true as const, status }))
        .catch(() => null);
      try {
        const next = await bridge.loadSettings(savedRoot);
        const statusResult = await statusPromise;
        if (cancelled) return;
        setSnapshot(next);
        if (statusResult) {
          setLaunch(statusResult.status);
          if (statusResult.status.phase === "failed") {
            setLaunchError(
              statusResult.status.error ?? "LMB ended with a problem. Check the launch log.",
            );
          }
        } else {
          // Unknown is not idle: start the watcher so this renderer cannot
          // expose an unlocked editing surface until the backend answers.
          setLaunch(conservativeRunningLaunch(savedRoot));
        }
        setBootStatus("ready");
      } catch (error) {
        const statusResult = await statusPromise;
        if (cancelled) return;
        if (statusResult?.status.phase === "running") {
          setLaunch(statusResult.status);
        } else if (!statusResult) {
          setLaunch(conservativeRunningLaunch(savedRoot));
        }
        setWelcomeError(errorMessage(error));
        setBootStatus("welcome");
      }
    }
    void boot();
    return () => {
      cancelled = true;
    };
  }, [bridge]);

  useEffect(() => {
    // Saved confirmations clear themselves, including Undo toasts. Hover or
    // keyboard focus pauses the timer so Undo is never yanked away mid-use.
    if (!toast || toastHovered) return;
    const id = window.setTimeout(() => {
      setToast((current) => (current?.id === toast.id ? null : current));
    }, 6500);
    return () => window.clearTimeout(id);
  }, [toast, toastHovered]);

  useEffect(() => {
    if (bootStatus !== "ready" || confirm || updatesOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setSearchOpen(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [bootStatus, confirm, updatesOpen]);

  // LMB's start lock is held for the lifetime of the game. Re-read when it
  // releases, so controls re-enable and any LMB-side repair is reflected.
  useEffect(() => {
    if (!snapshot?.locked) return;
    const root = snapshot.install.root;
    let cancelled = false;
    const id = window.setInterval(() => {
      void bridge
        .loadSettings(root)
        .then((next) => {
          if (cancelled) return;
          setSnapshot(next);
        })
        .catch(() => undefined);
    }, 1600);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [bridge, snapshot?.locked, snapshot?.install.root]);

  // Follow a Sobia-started LMB process. When it ends, re-read lmb.toml so the
  // lock and any repair LMB performed while exiting are reflected right away.
  useEffect(() => {
    if (launch.phase !== "running") return;
    let cancelled = false;
    let timer: number | undefined;
    let consecutiveErrors = 0;

    const poll = async () => {
      try {
        const next = await bridge.launchStatus();
        if (cancelled) return;
        consecutiveErrors = 0;
        setLaunchError((current) => (current?.includes("launch status") ? null : current));
        const root = next.root ?? snapshot?.install.root;
        if (next.phase !== "running") {
          let fresh: SettingsSnapshot | null = null;
          if (root) {
            try {
              fresh = await bridge.loadSettings(root);
            } catch {
              // The current snapshot is still a truthful last-known state.
            }
          }
          if (cancelled) return;
          if (fresh) setSnapshot(fresh);
          setLaunch(next);
          if (next.phase === "failed") {
            const message =
              next.error ?? "LMB exited unexpectedly. Check the launch log for the cause.";
            contentRef.current?.scrollTo?.({ top: 0 });
            setLaunchError(message);
            notify("error", message);
          } else if (next.phase === "exited") {
            notify("info", "LMB closed. Settings reloaded from disk.");
          }
          return;
        }
        setLaunch(next);
        if (root) {
          try {
            const fresh = await bridge.loadSettings(root);
            if (!cancelled) setSnapshot(fresh);
          } catch {
            // A read can fail briefly while LMB takes its start lock.
          }
        }
        if (!cancelled) {
          timer = window.setTimeout(() => void poll(), 900);
        }
      } catch (error) {
        if (cancelled) return;
        consecutiveErrors += 1;
        const message = `Sobia couldn’t read LMB’s launch status: ${errorMessage(error)}`;
        // A failed status read does not prove LMB exited. Keep the session
        // single-flight and editing locked while retrying.
        if (consecutiveErrors === 1) {
          contentRef.current?.scrollTo?.({ top: 0 });
          setLaunchError(message);
          notify("error", message);
        }
        timer = window.setTimeout(() => void poll(), 1200);
      }
    };

    timer = window.setTimeout(() => void poll(), 350);
    return () => {
      cancelled = true;
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [bridge, launch.phase, notify, snapshot?.install.root]);

  const allSettings = useMemo(
    () =>
      snapshot
        ? snapshot.pages.flatMap((page) => page.sections.flatMap((section) => section.settings))
        : [],
    [snapshot],
  );
  const activeSetting = useMemo(
    () => allSettings.find((setting) => setting.id === activeSettingId) ?? null,
    [activeSettingId, allSettings],
  );
  const page = snapshot?.pages.find((candidate) => candidate.id === view) ?? null;

  const navigate = (target: ViewId) => {
    setView(target);
    setActiveSettingId(null);
    setFocusRequest(null);
    contentRef.current?.scrollTo?.({ top: 0 });
  };

  const chooseFolder = async () => {
    if (busy || launching) return;
    setBusy(true);
    setWelcomeError(null);
    try {
      const selected = await bridge.chooseInstallFolder();
      if (!selected) return;
      const next = await bridge.loadSettings(selected);
      rememberInstall(selected);
      setSnapshot(next);
      setBootStatus("ready");
      setWelcomeError(null);
      setView("overview");
      setActiveSettingId(null);
      setFocusRequest(null);
    } catch (error) {
      if (snapshot) notify("error", errorMessage(error));
      else setWelcomeError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  const reload = async () => {
    if (!snapshot || busy) return;
    setBusy(true);
    try {
      const next = await bridge.loadSettings(snapshot.install.root);
      setSnapshot(next);
    } catch (error) {
      notify("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  const startLaunch = async () => {
    if (!snapshot || busy || launching) return;
    const root = snapshot.install.root;
    setBusy(true);
    setLaunchStarting(true);
    setLaunchError(null);
    setLaunchLog(null);
    setLaunchLogLoading(false);
    setAutoCloseArmed(false);
    try {
      const next = await bridge.startLaunch(root);
      if (next.phase === "failed") {
        const message =
          next.error ?? "LMB could not be started. Check the launch log for the cause.";
        setLaunch(next);
        contentRef.current?.scrollTo?.({ top: 0 });
        setLaunchError(message);
        notify("error", message);
        return;
      }
      if (next.phase === "running") setAutoCloseArmed(true);
      if (next.phase === "exited") {
        // A launcher can exit before the first watcher poll. Treat that as a
        // completed session rather than leaving the interface in "starting".
        try {
          setSnapshot(await bridge.loadSettings(root));
        } catch {
          // Keep the last-known snapshot; the user can reload manually.
        }
        notify("info", "LMB closed. Settings reloaded from disk.");
      }
      setLaunch(next);
    } catch (error) {
      if (errorCode(error) === "launchInProgress") {
        try {
          const status = await bridge.launchStatus();
          if (status.phase === "running") {
            setLaunch(status);
            setAutoCloseArmed(true);
            notify("info", "LMB is already running. Reattached to its session.");
            return;
          }
        } catch {
          // The backend confirmed a launch is in progress, but the follow-up
          // read failed. Enter the retrying running state rather than
          // releasing the edit lock on an unproven failure.
          setLaunch(conservativeRunningLaunch(root));
          notify("info", "LMB appears to be running. Checking its status…");
          return;
        }
      }
      const message = errorMessage(error);
      setLaunch({ phase: "failed", exitCode: null, error: message, root });
      contentRef.current?.scrollTo?.({ top: 0 });
      setLaunchError(message);
      notify("error", message);
    } finally {
      setLaunchStarting(false);
      setBusy(false);
    }
  };

  const showLaunchLog = async () => {
    if (!snapshot) return;
    setLaunchLogLoading(true);
    try {
      setLaunchLog(await bridge.readLaunchLog(launch.root ?? snapshot.install.root));
    } catch (error) {
      notify("error", `Sobia couldn’t read the launch log: ${errorMessage(error)}`);
    } finally {
      setLaunchLogLoading(false);
    }
  };

  const applyChanges = async (
    changes: SettingChange[],
    successMessage: string | null,
    offerUndo = true,
  ): Promise<boolean> => {
    if (!snapshot || busy || launching) return false;
    const current = snapshot;
    const focused = document.activeElement;
    focusAfterBusy.current = focused instanceof HTMLElement ? focused : null;
    const owningSetting =
      focused instanceof Element ? focused.closest<HTMLElement>("[data-setting-id]") : null;
    focusFallbackSetting.current =
      owningSetting?.dataset.settingId ?? (changes[0] ? settingIdFromPath(changes[0].path) : null);
    const undo = previousValues(current, changes);
    setBusy(true);
    try {
      const next = await bridge.applySettings({
        root: current.install.root,
        expectedRevision: current.revision,
        changes,
      });
      setSnapshot(next);
      if (successMessage) notify("success", successMessage, offerUndo ? undo : undefined);
      return true;
    } catch (error) {
      const code = errorCode(error);
      if (code === "staleRevision" || code === "locked") {
        try {
          setSnapshot(await bridge.loadSettings(current.install.root));
        } catch {
          // Keep the original error as the useful message.
        }
      }
      notify("error", errorMessage(error));
      return false;
    } finally {
      setBusy(false);
    }
  };

  const updateSetting = (setting: SettingView, value: JsonValue) => {
    if (!setting.editable || busy || launching) return;
    void applyChanges([{ path: setting.path, value }], `Saved · ${setting.label}`);
  };

  const detectPeak = async (applyCaptured: boolean) => {
    if (detectingPeak) return;
    setDetectingPeak(true);
    setPeakError(null);
    try {
      const info = await bridge.detectHdrDisplay();
      setDisplayPeak(info);
      if (
        applyCaptured &&
        info.hdrActive &&
        info.peakNits !== null &&
        snapshot &&
        !busy &&
        !launching &&
        snapshot.editable &&
        !snapshot.locked
      ) {
        const setting = settingByPath(snapshot, ["display", "hdr_peak_nits"]);
        if (setting?.editable && setting.value !== info.peakNits) {
          await applyChanges(
            [{ path: setting.path, value: info.peakNits }],
            `Peak brightness captured from main display · ${info.peakNits} nits`,
          );
        }
      }
    } catch (error) {
      setPeakError(errorMessage(error));
    } finally {
      setDetectingPeak(false);
    }
  };

  const requestRevert = (settings: SettingView[], context: string) => {
    const targets = settings.filter((setting) => setting.modified && setting.editable);
    if (targets.length === 0) return;
    setConfirm({
      title: targets.length === 1 ? `Revert “${targets[0]!.label}”?` : `Revert ${context}?`,
      message:
        targets.length === 1
          ? `This restores “${targets[0]!.label}” to its baseline value: ${targets[0]!.baseline === null ? "engine default" : JSON.stringify(targets[0]!.baseline)}. Other settings are untouched.`
          : `This restores ${targets.length} settings in “${context}” to the ${snapshot?.baseline.summary ?? "baseline"}. Nothing else in lmb.toml is rewritten.`,
      confirmLabel: targets.length === 1 ? "Revert setting" : "Revert changes",
      onConfirm: () => {
        setConfirm(null);
        void applyChanges(
          changesFor(targets),
          targets.length === 1
            ? `Reverted · ${targets[0]!.label}`
            : `Reverted ${targets.length} settings`,
        );
      },
    });
  };

  const resetHdrOverrides = async () => {
    if (!snapshot || busy || launching) return;
    const current = snapshot;
    const focused = document.activeElement;
    focusAfterBusy.current = focused instanceof HTMLElement ? focused : null;
    const owningSetting =
      focused instanceof Element ? focused.closest<HTMLElement>("[data-setting-id]") : null;
    focusFallbackSetting.current = owningSetting?.dataset.settingId ?? "hdr.hud-paper-white";
    setBusy(true);
    try {
      const next = await bridge.resetHdrOverrides({
        root: current.install.root,
        expectedRevision: current.revision,
      });
      setSnapshot(next);
      notify("success", "Startup HDR overrides removed");
    } catch (error) {
      notify("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  const requestResetHdrOverrides = () => {
    setConfirm({
      title: "Remove startup HDR overrides?",
      message:
        "LMB will return to its own HDR paper-white fallback. Scene paper-white and black-floor startup overrides may use the same value at the next launch until you pin them again.",
      confirmLabel: "Remove overrides",
      onConfirm: () => {
        setConfirm(null);
        void resetHdrOverrides();
      },
    });
  };

  const clearLegacyHudOverride = () => {
    if (!snapshot || busy || launching) return;
    void applyChanges(
      [{ path: ["overrides", "LARP_HDR_PAPER_WHITE"], value: null }],
      "Legacy HUD override cleared",
    );
  };

  const handleDlcFixApplied = (outcome: DlcFixOutcome, message: string) => {
    setSnapshot(outcome.snapshot);
    notify("success", message);
  };

  const applyBuiltinProfileById = async (profileId: string) => {
    if (!snapshot || busy || launching || profileWorking) return;
    const current = snapshot;
    const profile = BUILTIN_PROFILE_DEFINITIONS.find((candidate) => candidate.id === profileId);
    rememberProfileFocus();
    setBusy(true);
    setProfileWorking(`Applying ${profile?.name ?? "LMB"} profile and saving a backup…`);
    try {
      // Dialogs can stay open while LMB starts or another writer changes the
      // file. Pick up the newest revision and read-only state before asking
      // the backend to apply the confirmed profile.
      const latest = await bridge.loadSettings(current.install.root);
      if (!latest.editable || latest.locked) {
        setSnapshot(latest);
        notify(
          "error",
          latest.locked
            ? "LMB is running. Close it before applying a profile."
            : (latest.readOnlyReason ?? "Settings are read-only right now."),
        );
        return;
      }
      if (latest.revision !== current.revision) {
        setSnapshot(latest);
        notify(
          "error",
          "Settings changed while this confirmation was open. Review the refreshed settings and try again.",
        );
        return;
      }
      const next = await bridge.applyBuiltinProfile({
        root: current.install.root,
        expectedRevision: latest.revision,
        profileId,
      });
      setSnapshot(next);
      notify("success", `${profile?.name ?? "LMB"} profile applied`);
    } catch (error) {
      const code = errorCode(error);
      if (code === "staleRevision" || code === "locked") {
        try {
          setSnapshot(await bridge.loadSettings(current.install.root));
        } catch {
          // Keep the original error as the useful message.
        }
      }
      notify("error", errorMessage(error));
    } finally {
      setProfileWorking(null);
      setBusy(false);
    }
  };

  const requestApplyProfile = (profileId: string) => {
    if (!snapshot || busy || launching || profileWorking) return;
    const profile = BUILTIN_PROFILE_DEFINITIONS.find((candidate) => candidate.id === profileId);
    if (!profile) return;
    setConfirm({
      eyebrow: "LMB PROFILE",
      title: `Apply the ${profile.name} profile?`,
      message:
        "This replaces LMB's graphics-quality and raw-block tuning with the selected built-in preset. HDR targets, controls, paths and other personal settings stay as they are. Sobia saves a backup first.",
      confirmLabel: `Apply ${profile.name}`,
      onConfirm: () => {
        setConfirm(null);
        void applyBuiltinProfileById(profile.id);
      },
    });
  };

  const exportCurrentProfile = async () => {
    if (!snapshot || busy || launching || profileWorking) return;
    const current = snapshot;
    rememberProfileFocus();
    setBusy(true);
    setProfileWorking("Preparing a portable profile export…");
    try {
      const destination = await bridge.saveProfileExport(current.install.root);
      if (destination) {
        notify("success", `Profile exported to ${destination}`);
      }
    } catch (error) {
      notify("error", errorMessage(error));
    } finally {
      setProfileWorking(null);
      setBusy(false);
    }
  };

  const applyImportedProfileContents = async (selection: ProfileFileSelection) => {
    if (!snapshot || busy || launching || profileWorking) return;
    const current = snapshot;
    rememberProfileFocus();
    setBusy(true);
    setProfileWorking(`Importing ${selection.name} and saving a backup…`);
    try {
      const latest = await bridge.loadSettings(current.install.root);
      if (!latest.editable || latest.locked) {
        setSnapshot(latest);
        notify(
          "error",
          latest.locked
            ? "LMB is running. Close it before importing a profile."
            : (latest.readOnlyReason ?? "Settings are read-only right now."),
        );
        return;
      }
      if (latest.revision !== current.revision) {
        setSnapshot(latest);
        notify(
          "error",
          "Settings changed while this confirmation was open. Review the refreshed settings and try again.",
        );
        return;
      }
      const next = await bridge.applyImportedProfile({
        root: current.install.root,
        expectedRevision: latest.revision,
        contents: selection.contents,
      });
      setSnapshot(next);
      notify("success", `Imported profile “${selection.name}” applied`);
    } catch (error) {
      const code = errorCode(error);
      if (code === "staleRevision" || code === "locked") {
        try {
          setSnapshot(await bridge.loadSettings(current.install.root));
        } catch {
          // Keep the original error as the useful message.
        }
      }
      notify("error", errorMessage(error));
    } finally {
      setProfileWorking(null);
      setBusy(false);
    }
  };

  const importProfile = async () => {
    if (!snapshot || busy || launching || profileWorking) return;
    setBusy(true);
    setProfileWorking("Reading a profile file…");
    try {
      const selection = await bridge.pickProfileFile();
      if (!selection) return;
      setBusy(false);
      setProfileWorking(null);
      const ignored = selection.strippedKeys.length;
      setConfirm({
        eyebrow: "IMPORT PROFILE",
        title: `Import “${selection.name}”?`,
        message:
          `This applies ${selection.settingCount} portable setting${selection.settingCount === 1 ? "" : "s"} from the profile file.` +
          (ignored > 0
            ? ` ${ignored} machine-specific or unsupported value${ignored === 1 ? " is" : "s are"} left out.`
            : "") +
          " Values present in the file replace the matching current settings, including portable display/HDR or control values if the file contains them. Paths and unsupported fields are left out. Sobia saves a backup first.",
        confirmLabel: "Import and apply",
        onConfirm: () => {
          setConfirm(null);
          void applyImportedProfileContents(selection);
        },
      });
    } catch (error) {
      notify("error", errorMessage(error));
    } finally {
      setProfileWorking(null);
      setBusy(false);
    }
  };

  const undoLast = () => {
    if (!toast?.undo || toast.undo.length === 0 || busy || launching) return;
    const changes = toast.undo;
    setToast(null);
    void applyChanges(changes, "Change undone", false);
  };

  useEffect(() => {
    if (bootStatus !== "ready" || !snapshot || autoPeakAttempted.current) return;
    autoPeakAttempted.current = true;
    void detectPeak(true);
    // The initial capture runs once when the studio becomes ready; Refresh
    // from display requests another read on demand.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bootStatus]);

  if (bootStatus === "booting") {
    return (
      <div className="boot-screen" role="status" aria-live="polite">
        <img src="/sobia-mark.svg" alt="" className="boot-mark" width="58" height="58" />
        <LoaderCircle size={18} className="spin" aria-hidden="true" />
        <span>Waking Sobia…</span>
      </div>
    );
  }

  if (bootStatus === "welcome" || !snapshot) {
    return (
      <WelcomeScreen busy={busy} error={welcomeError} onChooseFolder={() => void chooseFolder()} />
    );
  }

  const locked = snapshot.locked;
  const working = busy || launching;
  const disabled = working || !snapshot.editable || locked;
  const searchSelect = (setting: SettingView, pageId: string) => {
    setSearchOpen(false);
    setView(pageId as ViewId);
    setActiveSettingId(setting.id);
    setFocusRequest((current) => ({
      settingId: setting.id,
      nonce: (current?.nonce ?? 0) + 1,
    }));
  };

  return (
    <div className={`app-shell${busy && !launching ? " is-writing" : ""}`}>
      <TopBar
        pages={snapshot.pages}
        view={view}
        changedCount={snapshot.changedCount}
        zoomPercent={appZoom.percent}
        canZoomIn={appZoom.canZoomIn}
        canZoomOut={appZoom.canZoomOut}
        onZoomIn={appZoom.zoomIn}
        onZoomOut={appZoom.zoomOut}
        onZoomReset={appZoom.resetZoom}
        onNavigate={navigate}
        onSearch={() => setSearchOpen(true)}
        onUpdates={() => setUpdatesOpen(true)}
      />

      <div className={`workspace${view === "profiles" ? " workspace--profiles" : ""}`}>
        <main className="content-scroll" ref={contentRef} id="main-content">
          {launchError && (
            <LaunchFailure
              message={launchError}
              log={launchLog}
              loadingLog={launchLogLoading}
              onLoadLog={() => void showLaunchLog()}
              onDismiss={() => setLaunchError(null)}
            />
          )}
          {snapshot.notices.length > 0 && <Notices notices={snapshot.notices} />}
          {view === "overview" && (
            <OverviewPage
              snapshot={snapshot}
              busy={disabled}
              onNavigate={navigate}
              onChangeFolder={() => void chooseFolder()}
            />
          )}
          {view === "profiles" && (
            <ProfilesPage
              snapshot={snapshot}
              disabled={disabled}
              previewOnly={bridge.profilesReadOnly === true}
              working={profileWorking}
              onApply={requestApplyProfile}
              onImport={() => void importProfile()}
              onExport={() => void exportCurrentProfile()}
            />
          )}
          {view === "changed" && (
            <ChangedPage
              snapshot={snapshot}
              busy={disabled}
              onNavigate={navigate}
              onInspect={(setting) => setActiveSettingId(setting.id)}
              onRevertSettings={requestRevert}
            />
          )}
          {view === "appearance" && (
            <AppearancePage
              theme={theme}
              reducedMotion={reducedMotion}
              onReducedMotionChange={setReducedMotion}
            />
          )}
          {page && (
            <SettingsPageView
              key={`${page.id}:${focusRequest?.nonce ?? 0}`}
              bridge={bridge}
              snapshot={snapshot}
              page={page}
              busy={working}
              displayPeak={displayPeak}
              detectingPeak={detectingPeak}
              peakError={peakError}
              selectedSettingId={activeSettingId}
              focusRequest={focusRequest}
              showAllSettings={showAllSettings}
              onShowAllSettingsChange={setShowAllSettings}
              onInspect={(setting) => setActiveSettingId(setting.id)}
              onChange={updateSetting}
              onRevertSettings={requestRevert}
              onResetHdrOverrides={requestResetHdrOverrides}
              onClearLegacyHudOverride={clearLegacyHudOverride}
              onDlcFixApplied={handleDlcFixApplied}
              autoCloseOnLaunch={autoCloseOnLaunch}
              onAutoCloseChange={setAutoCloseOnLaunch}
              onRefreshPeak={() => void detectPeak(true)}
            />
          )}
        </main>
        {view !== "profiles" && (
          <div className="insight-column">
            <InsightPanel
              snapshot={snapshot}
              view={view}
              page={page}
              activeSetting={activeSetting}
              busy={disabled}
              onRevertSetting={(setting) => requestRevert([setting], setting.label)}
            />
          </div>
        )}
      </div>

      <PlayBar
        snapshot={snapshot}
        busy={busy}
        launching={launching}
        preview={bridge.mode === "demo"}
        onPlay={bridge.mode === "demo" ? undefined : () => void startLaunch()}
        onReload={() => void reload()}
      />

      {searchOpen && !confirm && !updatesOpen && (
        <SearchPalette
          snapshot={snapshot}
          onClose={() => setSearchOpen(false)}
          onSelect={searchSelect}
        />
      )}
      {confirm && (
        <ConfirmDialog
          eyebrow={confirm.eyebrow}
          title={confirm.title}
          message={confirm.message}
          confirmLabel={confirm.confirmLabel}
          onConfirm={confirm.onConfirm}
          onCancel={() => setConfirm(null)}
        />
      )}
      {updatesOpen && (
        <UpdateDialog
          bridge={bridge}
          lmbVersion={snapshot.install.version}
          onClose={() => setUpdatesOpen(false)}
        />
      )}
      {toast && (
        <Toast
          toast={toast}
          onDismiss={() => setToast(null)}
          onUndo={toast.undo?.length && !disabled ? undoLast : undefined}
          onInteractionChange={setToastHovered}
        />
      )}
    </div>
  );
}

function Notices({ notices }: { notices: SettingsSnapshot["notices"] }) {
  return (
    <div className="notice-stack">
      {notices.map((notice) => (
        <div className={`notice notice--${notice.severity}`} key={notice.id} role="note">
          {notice.severity === "info" ? (
            <Info size={17} aria-hidden="true" />
          ) : (
            <CircleAlert size={17} aria-hidden="true" />
          )}
          <div>
            <strong>{notice.title}</strong>
            <span>{notice.message}</span>
          </div>
        </div>
      ))}
    </div>
  );
}

function Toast({
  toast,
  onDismiss,
  onUndo,
  onInteractionChange,
}: {
  toast: ToastState;
  onDismiss: () => void;
  onUndo?: () => void;
  onInteractionChange: (active: boolean) => void;
}) {
  const Icon =
    toast.tone === "success" ? CheckCircle2 : toast.tone === "error" ? CircleAlert : Info;
  return (
    <div
      className={`toast toast--${toast.tone}`}
      role={toast.tone === "error" ? "alert" : "status"}
      onMouseEnter={() => onInteractionChange(true)}
      onMouseLeave={(event) => {
        if (!event.currentTarget.contains(document.activeElement)) onInteractionChange(false);
      }}
      onFocusCapture={() => onInteractionChange(true)}
      onBlur={(event) => {
        if (
          !event.currentTarget.contains(event.relatedTarget as Node | null) &&
          !event.currentTarget.matches(":hover")
        ) {
          onInteractionChange(false);
        }
      }}
    >
      <Icon size={17} aria-hidden="true" />
      <span className="toast__message">{toast.message}</span>
      {onUndo && (
        <button type="button" className="toast__undo" onClick={onUndo}>
          <Undo2 size={13} aria-hidden="true" />
          Undo
        </button>
      )}
      <button
        type="button"
        className="toast__close"
        onClick={onDismiss}
        aria-label="Dismiss message"
      >
        <X size={14} aria-hidden="true" />
      </button>
    </div>
  );
}
