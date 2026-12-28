import { MemoryStick } from "lucide-react";

interface LaunchBehaviorCardProps {
  autoClose: boolean;
  disabled: boolean;
  onChange: (enabled: boolean) => void;
}

/**
 * A Sobia-only memory preference. It is stored in WebView local storage, not
 * lmb.toml, and does not change how LMB itself launches.
 */
export function LaunchBehaviorCard({ autoClose, disabled, onChange }: LaunchBehaviorCardProps) {
  const titleId = "auto-close-title";
  return (
    <section className="launch-pref" aria-labelledby={titleId}>
      <div className="launch-pref__icon" aria-hidden="true">
        <MemoryStick size={19} />
      </div>
      <div className="launch-pref__copy">
        <div className="eyebrow">MEMORY SAVER · SOBIA PREFERENCE</div>
        <h3 id={titleId}>Close Sobia while you play</h3>
        <p>
          {autoClose
            ? "After a short check that LMB started, Sobia closes its window to free WebView memory for the game. Reopen Sobia after your session to reload settings. If LMB fails immediately, Sobia stays open with the error."
            : "Sobia stays open while LMB runs, keeping live launch status, the log excerpt, and automatic settings reload after exit. No driver or game setting changes; this is saved only on this PC."}
        </p>
      </div>
      <div className="launch-pref__control">
        <span className="launch-pref__state" aria-hidden="true">
          {autoClose ? "On" : "Off"}
        </span>
        <button
          type="button"
          role="switch"
          aria-checked={autoClose}
          aria-labelledby={titleId}
          className={`switch${autoClose ? " is-on" : ""}`}
          disabled={disabled}
          onClick={() => onChange(!autoClose)}
        >
          <span className="switch__thumb" aria-hidden="true" />
        </button>
      </div>
    </section>
  );
}
