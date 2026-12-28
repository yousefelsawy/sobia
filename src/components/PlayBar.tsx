import { LoaderCircle, LockKeyhole, Play, RotateCw } from "lucide-react";

import type { SettingsSnapshot } from "../lib/types";

interface PlayBarProps {
  snapshot: SettingsSnapshot;
  busy: boolean;
  launching: boolean;
  preview?: boolean;
  onPlay?: () => void;
  onReload: () => void;
}

export function PlayBar({ snapshot, busy, launching, preview, onPlay, onReload }: PlayBarProps) {
  const running = snapshot.locked || launching;
  const starting = launching && !snapshot.locked;
  const status = starting
    ? "Starting LMB…"
    : running
      ? "LMB is running"
      : busy
        ? "Saving…"
        : snapshot.editable
          ? "Ready to launch"
          : "Read-only settings";
  const supported = snapshot.install.isLmb && snapshot.install.supported;
  const playDisabled =
    !onPlay || busy || running || !snapshot.install.launcherPresent || !supported;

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
          <RotateCw size={14} aria-hidden="true" />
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
            : !supported
              ? "Sobia only launches an install matching its verified LMB compatibility contract"
              : preview
                ? "This browser preview uses synthetic data and never launches a game"
                : !onPlay
                  ? "Launch integration is not connected in this view"
                  : `Launch LMB with ${snapshot.baseline.presetName}`
        }
      >
        {starting ? (
          <LoaderCircle size={19} className="spin play-button__icon" aria-hidden="true" />
        ) : (
          <Play
            size={19}
            fill="currentColor"
            strokeWidth={0}
            className="play-button__icon"
            aria-hidden="true"
          />
        )}
        <span>{starting ? "Starting…" : running ? "Running" : "Play"}</span>
        <span className="play-button__meta">via LMB</span>
      </button>
    </footer>
  );
}
