import { LoaderCircle, RotateCcw, ShieldAlert, ShieldCheck } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import type { Bridge } from "../lib/bridge";
import { errorCode, errorMessage } from "../lib/bridge";
import type { RtxHdrView } from "../lib/types";

interface RtxHdrCardProps {
  bridge: Bridge;
  root: string;
  disabled: boolean;
}

type Phase = "loading" | "ready" | "working" | "failed";

/**
 * Consent-gated, per-game NVIDIA driver profile control. Sobia never edits
 * NVIDIA settings just because HDR is enabled: the button opens an explicit
 * explanation, then Windows asks for administrator approval.
 */
export function RtxHdrCard({ bridge, root, disabled }: RtxHdrCardProps) {
  const [view, setView] = useState<RtxHdrView | null>(null);
  const [phase, setPhase] = useState<Phase>("loading");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const disableRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (confirming) cancelRef.current?.focus();
  }, [confirming]);

  const refresh = useCallback(async () => {
    setPhase("loading");
    setError(null);
    try {
      setView(await bridge.rtxHdrStatus(root));
      setPhase("ready");
    } catch (reason) {
      setError(errorMessage(reason));
      setPhase("failed");
    }
  }, [bridge, root]);

  useEffect(() => {
    let cancelled = false;
    void bridge
      .rtxHdrStatus(root)
      .then((next) => {
        if (!cancelled) {
          setView(next);
          setPhase("ready");
        }
      })
      .catch((reason: unknown) => {
        if (!cancelled) {
          setError(errorMessage(reason));
          setPhase("failed");
        }
      });
    return () => {
      cancelled = true;
    };
  }, [bridge, root]);

  const disable = async () => {
    setConfirming(false);
    setPhase("working");
    setError(null);
    setNotice(null);
    try {
      let next: RtxHdrView;
      try {
        next = await bridge.disableRtxHdr(root);
      } catch (reason) {
        if (errorCode(reason) !== "rtxElevationRequired") throw reason;
        // The regular attempt has already saved the original driver values.
        // Only now ask Windows to elevate the narrowly scoped profile write.
        next = await bridge.disableRtxHdrElevated(root);
      }
      setView(next);
      setNotice(
        next.available === true && next.enabled === false
          ? "RTX HDR is now off in this game's NVIDIA profile. Restart the game if it is already running."
          : "Sobia could not confirm the driver state after the change. Review the status below; no success was assumed.",
      );
      setPhase("ready");
    } catch (reason) {
      setError(
        errorCode(reason) === "rtxElevationFailed"
          ? `${errorMessage(reason)} You can also run Sobia as administrator and try again.`
          : errorMessage(reason),
      );
      setPhase("failed");
    }
  };

  const restore = async () => {
    setPhase("working");
    setError(null);
    setNotice(null);
    try {
      let next: RtxHdrView;
      try {
        next = await bridge.restoreRtxHdr(root);
      } catch (reason) {
        if (errorCode(reason) !== "rtxElevationRequired") throw reason;
        next = await bridge.restoreRtxHdrElevated(root);
      }
      setView(next);
      setNotice("The original NVIDIA profile values saved by Sobia were restored.");
      setPhase("ready");
    } catch (reason) {
      setError(
        errorCode(reason) === "rtxElevationFailed"
          ? `${errorMessage(reason)} You can also run Sobia as administrator and try Restore again.`
          : errorMessage(reason),
      );
      setPhase("failed");
    }
  };

  const available = view?.available === true;
  const working = phase === "working";
  const locked = disabled || working;
  const enabled = view?.enabled === true;

  return (
    <section className="rtx-card" aria-labelledby="rtx-card-title">
      <div className="rtx-card__icon" aria-hidden="true">
        {available ? (
          enabled ? (
            <ShieldAlert size={20} />
          ) : (
            <ShieldCheck size={20} />
          )
        ) : (
          <ShieldAlert size={20} />
        )}
      </div>
      <div className="rtx-card__copy">
        <div className="eyebrow">NVIDIA DRIVER PROFILE</div>
        <h3 id="rtx-card-title">RTX HDR overlap</h3>
        <p>
          Driver-level RTX HDR can tone-map the game a second time, making HDR look grey or washed
          out. Sobia can switch off RTX HDR in this game&apos;s own NVIDIA profile without changing
          your other games. Changing a driver profile requires administrator rights; Windows will
          show a UAC prompt.
        </p>

        {phase === "loading" && (
          <p className="rtx-card__status" role="status">
            <LoaderCircle size={14} className="spin" aria-hidden="true" /> Reading this game&apos;s
            NVIDIA profile…
          </p>
        )}
        {phase === "failed" && view?.available !== true && (
          <div className="rtx-card__message is-error" role="alert">
            {error}
          </div>
        )}
        {view && !view.available && phase !== "loading" && (
          <div className="rtx-card__message" role="status">
            {view.detail ?? "NVIDIA RTX HDR profile control is not available for this install."}
          </div>
        )}
        {available && (
          <div className="rtx-card__facts" aria-label="NVIDIA profile status">
            <span className={`rtx-badge${enabled ? " is-on" : ""}`}>
              {enabled ? "RTX HDR active in driver" : "RTX HDR not active in driver"}
            </span>
            {view.profileName && (
              <span>
                Profile <strong>{view.profileName}</strong>
              </span>
            )}
            {view.pendingBackup && <span>Original values backed up</span>}
          </div>
        )}
        {notice && (
          <div className="rtx-card__message" role="status">
            {notice}
          </div>
        )}
        {error && (phase !== "failed" || available) && (
          <div className="rtx-card__message is-error" role="alert">
            {error}
          </div>
        )}
        {confirming && (
          <div className="rtx-card__confirm" role="group" aria-label="Confirm RTX HDR change">
            <p>
              Change this game&apos;s NVIDIA profile? Sobia will back up the original values, then
              disable the game&apos;s RTX HDR override. Windows will ask for administrator approval;
              declining it leaves the profile unchanged.
            </p>
            <div className="rtx-card__actions">
              <button
                ref={cancelRef}
                type="button"
                className="button button--quiet"
                disabled={working}
                onClick={() => {
                  setConfirming(false);
                  window.setTimeout(() => disableRef.current?.focus(), 0);
                }}
              >
                Cancel
              </button>
              <button
                type="button"
                className="button button--primary"
                disabled={disabled || working}
                onClick={() => void disable()}
              >
                Continue with administrator rights
              </button>
            </div>
          </div>
        )}
      </div>
      <div className="rtx-card__actions">
        {(!view || !view.available) && phase !== "loading" && (
          <button
            ref={disableRef}
            type="button"
            className="button button--quiet"
            disabled={locked}
            onClick={() => void refresh()}
          >
            <RotateCcw size={13} aria-hidden="true" />
            Retry
          </button>
        )}
        {available && enabled && !confirming && (
          <button
            ref={disableRef}
            type="button"
            className="button button--quiet rtx-disabled"
            disabled={locked}
            onClick={() => setConfirming(true)}
          >
            <ShieldAlert size={15} aria-hidden="true" />
            {working ? "Waiting for Windows…" : "Disable RTX HDR for this game…"}
          </button>
        )}
        {available && !enabled && view.pendingBackup && (
          <button
            type="button"
            className="button button--quiet"
            disabled={locked}
            onClick={() => void restore()}
          >
            <RotateCcw size={13} aria-hidden="true" />
            Restore original RTX HDR
          </button>
        )}
        {available && !enabled && !view.pendingBackup && (
          <button type="button" className="button button--quiet" disabled>
            <ShieldCheck size={15} aria-hidden="true" />
            No RTX HDR override active
          </button>
        )}
      </div>
    </section>
  );
}
