import { CheckCircle2, CircleAlert, Info, LoaderCircle, Undo2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { AppearancePage } from "./components/AppearancePage";
import { ChangedPage } from "./components/ChangedPage";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { InsightPanel } from "./components/InsightPanel";
import { OverviewPage } from "./components/OverviewPage";
import { PlayBar } from "./components/PlayBar";
import { SearchPalette } from "./components/SearchPalette";
import { SettingsPageView, type FocusRequest } from "./components/SettingsPageView";
import { TopBar } from "./components/TopBar";
import { WelcomeScreen } from "./components/WelcomeScreen";
import { errorCode, errorMessage, getDefaultBridge, type Bridge } from "./lib/bridge";
import { settingByPath } from "./lib/types";
import type { JsonValue, SettingChange, SettingsSnapshot, SettingView, ViewId } from "./lib/types";
import { loadReducedMotion, saveReducedMotion } from "./theme/themeStorage";
import { useTheme } from "./theme/useTheme";
import "./styles/app.css";

const INSTALL_STORAGE_KEY = "sobia.install.v1";
const defaultBridge = getDefaultBridge();

interface ToastState {
  id: number;
  tone: "success" | "error" | "info";
  message: string;
  undo?: SettingChange[];
}

interface ConfirmState {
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

function changesFor(settings: SettingView[]): SettingChange[] {
  return settings.map((setting) => ({
    path: setting.path,
    value: setting.baseline === null ? null : setting.baseline,
  }));
}

function previousValues(snapshot: SettingsSnapshot, changes: SettingChange[]): SettingChange[] {
  return changes.map((change) => {
    const previous = settingByPath(snapshot, change.path);
    return { path: change.path, value: previous?.value ?? null };
  });
}

export default function App({ bridge = defaultBridge }: AppProps) {
  const theme = useTheme();
  const [reducedMotion, setReducedMotionState] = useState<boolean | null>(() =>
    loadReducedMotion(),
  );
  const [bootStatus, setBootStatus] = useState<"booting" | "welcome" | "ready">("booting");
  const [welcomeError, setWelcomeError] = useState<string | null>(null);
  const [snapshot, setSnapshot] = useState<SettingsSnapshot | null>(null);
  const [view, setView] = useState<ViewId>("overview");
  const [activeSettingId, setActiveSettingId] = useState<string | null>(null);
  const [focusRequest, setFocusRequest] = useState<FocusRequest | null>(null);
  const [busy, setBusy] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const launching = false;
  const toastCounter = useRef(0);
  const contentRef = useRef<HTMLElement>(null);

  const notify = useCallback(
    (tone: ToastState["tone"], message: string, undo?: SettingChange[]) => {
      toastCounter.current += 1;
      setToast({ id: toastCounter.current, tone, message, undo });
    },
    [],
  );

  const setReducedMotion = (value: boolean | null) => {
    setReducedMotionState(value);
    try {
      saveReducedMotion(value);
    } catch {
      // The in-memory preference still works for this session.
    }
  };

  useEffect(() => {
    const root = document.documentElement;
    if (reducedMotion === true) root.dataset.reducedMotion = "true";
    else delete root.dataset.reducedMotion;
  }, [reducedMotion]);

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
        setBootStatus("welcome");
        return;
      }
      try {
        const next = await bridge.loadSettings(savedRoot);
        if (cancelled) return;
        setSnapshot(next);
        setBootStatus("ready");
      } catch (error) {
        if (cancelled) return;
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
    if (!toast) return;
    const id = window.setTimeout(() => {
      setToast((current) => (current?.id === toast.id ? null : current));
    }, 6500);
    return () => window.clearTimeout(id);
  }, [toast]);

  useEffect(() => {
    if (bootStatus !== "ready") return;
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setSearchOpen(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [bootStatus]);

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
    if (busy) return;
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

  const applyChanges = async (
    changes: SettingChange[],
    successMessage: string | null,
    offerUndo = true,
  ): Promise<boolean> => {
    if (!snapshot || busy) return false;
    const current = snapshot;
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
    if (!setting.editable || busy) return;
    void applyChanges([{ path: setting.path, value }], `Saved · ${setting.label}`);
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
    if (!snapshot || busy) return;
    const current = snapshot;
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
        "LMB will return to its coupled HDR Paper White fallback. The HUD and scene may use the same value at the next launch until you pin them again.",
      confirmLabel: "Remove overrides",
      onConfirm: () => {
        setConfirm(null);
        void resetHdrOverrides();
      },
    });
  };

  const undoLast = () => {
    if (!toast?.undo || toast.undo.length === 0) return;
    const changes = toast.undo;
    setToast(null);
    void applyChanges(changes, "Change undone", false);
  };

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
  const disabled = busy || !snapshot.editable || locked;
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
    <div className="app-shell">
      <TopBar
        pages={snapshot.pages}
        view={view}
        changedCount={snapshot.changedCount}
        onNavigate={navigate}
        onSearch={() => setSearchOpen(true)}
      />

      <div className="workspace">
        <main className="content-scroll" ref={contentRef} id="main-content">
          {snapshot.notices.length > 0 && <Notices notices={snapshot.notices} />}
          {view === "overview" && (
            <OverviewPage
              snapshot={snapshot}
              busy={busy}
              onNavigate={navigate}
              onChangeFolder={() => void chooseFolder()}
            />
          )}
          {view === "changed" && (
            <ChangedPage
              snapshot={snapshot}
              busy={busy || disabled}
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
              snapshot={snapshot}
              page={page}
              busy={busy}
              selectedSettingId={activeSettingId}
              focusRequest={focusRequest}
              onInspect={(setting) => setActiveSettingId(setting.id)}
              onChange={updateSetting}
              onRevertSettings={requestRevert}
              onResetHdrOverrides={requestResetHdrOverrides}
            />
          )}
        </main>
        <div className="insight-column">
          <InsightPanel
            snapshot={snapshot}
            view={view}
            page={page}
            activeSetting={activeSetting}
            busy={busy || disabled}
            onRevertSetting={(setting) => requestRevert([setting], setting.label)}
          />
        </div>
      </div>

      <PlayBar
        snapshot={snapshot}
        busy={busy}
        launching={launching}
        onReload={() => void reload()}
      />

      {searchOpen && (
        <SearchPalette
          snapshot={snapshot}
          onClose={() => setSearchOpen(false)}
          onSelect={searchSelect}
        />
      )}
      {confirm && (
        <ConfirmDialog
          title={confirm.title}
          message={confirm.message}
          confirmLabel={confirm.confirmLabel}
          onConfirm={confirm.onConfirm}
          onCancel={() => setConfirm(null)}
        />
      )}
      {toast && (
        <Toast
          toast={toast}
          onDismiss={() => setToast(null)}
          onUndo={toast.undo?.length ? undoLast : undefined}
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
}: {
  toast: ToastState;
  onDismiss: () => void;
  onUndo?: () => void;
}) {
  const Icon =
    toast.tone === "success" ? CheckCircle2 : toast.tone === "error" ? CircleAlert : Info;
  return (
    <div
      className={`toast toast--${toast.tone}`}
      role={toast.tone === "error" ? "alert" : "status"}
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
