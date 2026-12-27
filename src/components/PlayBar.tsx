import { LockKeyhole, Play, RefreshCw } from "lucide-react";

import type { SettingsSnapshot } from "../lib/types";

interface PlayBarProps {
  snapshot: SettingsSnapshot;
  busy: boolean;
  launching: boolean;
  onPlay?: () => void;
  onReload: () => void;
}

export function PlayBar({ snapshot, busy, launching, onPlay, onReload }: PlayBarProps) {
  const running = snapshot.locked || launching;
  const status = running
    ? "LMB is running"
    : busy
      ? "Saving…"
      : snapshot.editable
        ? "Ready to launch"
        : "Read-only settings";
  const playDisabled = !onPlay || busy || running || !snapshot.install.launcherPresent;

  return (
    <footer className="playbar">
      <div className="playbar__status">
        <span
          className={`status-dot${running ? " is-pulsing" : ""}${snapshot.editable ? " is-good" : " is-warning"}`}
          aria-hidden="true"
        />
        <span className="playbar__status-copy">
          <strong>{status}</strong>
          <span>{snapshot.baseline.summary}</span>
        </span>
      </div>
      <div className="playbar__center">
        <span className="playbar__install">LMB {snapshot.install.version ?? "unknown"}</span>
        <button type="button" className="playbar__reload" onClick={onReload} disabled={busy}>
          <RefreshCw size={13} aria-hidden="true" />
          Reload
        </button>
        {snapshot.locked && <LockKeyhole size={13} aria-hidden="true" />}
      </div>
      <button
        type="button"
        className="play-button"
        disabled={playDisabled}
        onClick={onPlay}
        title={
          running
            ? "Finish the current LMB session before launching again"
            : !onPlay
              ? "Launch integration is not connected in this view"
              : `Launch LMB with ${snapshot.baseline.presetName}`
        }
      >
        <Play size={18} fill="currentColor" aria-hidden="true" />
        <span>{launching ? "Starting…" : running ? "Running" : "Play"}</span>
        <span className="play-button__meta">via LMB</span>
      </button>
    </footer>
  );
}
