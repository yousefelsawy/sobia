import {
  Download,
  ExternalLink,
  LoaderCircle,
  PackageCheck,
  PackageX,
  ShieldAlert,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";

import type { Bridge } from "../lib/bridge";
import { errorMessage } from "../lib/bridge";
import type { DlcFixOutcome, DlcFixStatus } from "../lib/types";

interface DlcFixCardProps {
  bridge: Bridge;
  root: string;
  expectedRevision: string;
  disabled: boolean;
  readOnlyReason?: string | null;
  onApplied: (outcome: DlcFixOutcome, message: string) => void;
}

/**
 * The only DLC-fix surface in Sobia. It manages just LARP_RUNTIME_DLL and an
 * optional managed download of larp_runtime.zip from the upstream repository.
 * No third-party DLL is bundled with Sobia and TrueKeys is not handled here.
 */
export function DlcFixCard({
  bridge,
  root,
  expectedRevision,
  disabled,
  readOnlyReason,
  onApplied,
}: DlcFixCardProps) {
  const [status, setStatus] = useState<DlcFixStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [working, setWorking] = useState<"downloading" | "enabling" | "disabling" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirmDownload, setConfirmDownload] = useState(false);
  const [statusNonce, setStatusNonce] = useState(0);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const confirmReturnFocus = useRef<HTMLElement | null>(null);

  useEffect(() => {
    let cancelled = false;
    void bridge
      .dlcFixStatus(root)
      .then((next) => {
        if (!cancelled) {
          setStatus(next);
          setError(null);
          setLoading(false);
        }
      })
      .catch((reason: unknown) => {
        if (!cancelled) {
          setError(errorMessage(reason));
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [bridge, root, statusNonce]);

  useEffect(() => {
    if (!confirmDownload) return;
    cancelRef.current?.focus();
    const returnFocus = confirmReturnFocus.current;
    return () => {
      confirmReturnFocus.current = null;
      returnFocus?.focus();
    };
  }, [confirmDownload]);

  const downloadAndEnable = async () => {
    setConfirmDownload(false);
    setWorking("downloading");
    setError(null);
    setNotice(null);
    try {
      const outcome = await bridge.dlcFixDownloadAndEnable(root, expectedRevision);
      setStatus(outcome.status);
      setNotice(
        "The verified DLL is stored in Sobia's data folder and LARP_RUNTIME_DLL is now set. LMB reads it at the next launch.",
      );
      onApplied(outcome, "DLC fix downloaded and enabled");
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setWorking(null);
    }
  };

  const disable = async () => {
    setWorking("disabling");
    setError(null);
    setNotice(null);
    try {
      const outcome = await bridge.dlcFixDisable(root, expectedRevision);
      setStatus(outcome.status);
      setNotice(
        "LARP_RUNTIME_DLL was removed. The cached DLL stays in Sobia's data folder for a later re-enable; you can delete it there yourself.",
      );
      onApplied(outcome, "DLC fix disabled");
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setWorking(null);
    }
  };

  const busy = working !== null;
  const locked = disabled || busy;
  const freshDownload = status ? !status.dllReady : false;

  return (
    <section className="dlc-card" aria-labelledby="dlc-card-title">
      <div className="dlc-card__top">
        <div className="dlc-card__icon" aria-hidden="true">
          {status?.active ? <PackageCheck size={20} /> : <PackageX size={20} />}
        </div>
        <div className="dlc-card__copy">
          <div className="eyebrow">COMMUNITY DLC COMPATIBILITY</div>
          <h3 id="dlc-card-title">DLC fix for LMB 0.9.x</h3>
          <p>
            LMB 0.9.x can launch with <code>LARP_OWNED=none</code>, hiding Ultimate Edition Upgrade
            and Vice City Pack content. This optional community fix sets only{" "}
            <code>[overrides] LARP_RUNTIME_DLL</code> to a verified runtime DLL.
          </p>
        </div>
        {status && !loading && (
          <span className={`dlc-badge${status.active ? " is-on" : ""}`}>
            {status.active ? "Active" : status.dllReady ? "Downloaded" : "Not installed"}
          </span>
        )}
      </div>

      {loading && (
        <p className="dlc-card__status" role="status">
          <LoaderCircle size={14} className="spin" aria-hidden="true" /> Checking the DLC fix
          status…
        </p>
      )}

      {status && (
        <>
          <div className="dlc-card__source" role="note">
            <ShieldAlert size={15} aria-hidden="true" />
            <p>
              <strong>Downloaded from the community repository, never bundled by Sobia.</strong>{" "}
              Source: <code>{status.sourceRepository}</code> · release{" "}
              <code>{status.releaseTag}</code> · <code>{status.assetName}</code> · license{" "}
              {status.license}. The DLL is an unsigned third-party build; Windows may warn about it.
              Only the DLC fix is downloaded here — the TrueKeys bridge is not installed or changed.
            </p>
          </div>
          <div className="dlc-card__facts" aria-label="DLC fix details">
            <span>
              Pinned archive SHA-256 <code>{status.assetSha256.slice(0, 16)}…</code>
            </span>
            <span>
              Managed DLL <code>{status.managedDllPath}</code>
            </span>
            {status.overridePath && (
              <span>
                Current <code>LARP_RUNTIME_DLL</code>: <code>{status.overridePath}</code>
              </span>
            )}
          </div>
          {status.foreignOverride && (
            <div className="dlc-card__message is-warning" role="alert">
              A different <code>LARP_RUNTIME_DLL</code> is already configured. Sobia will not
              overwrite or remove another tool&apos;s runtime override.
            </div>
          )}
        </>
      )}

      {notice && (
        <div className="dlc-card__message" role="status">
          {notice}
        </div>
      )}
      {error && (
        <div className="dlc-card__message is-error" role="alert">
          {error}
          <button
            type="button"
            className="button button--quiet dlc-card__retry"
            disabled={busy}
            onClick={() => {
              setLoading(true);
              setError(null);
              setStatusNonce((value) => value + 1);
            }}
          >
            Retry status
          </button>
        </div>
      )}
      {confirmDownload && status && (
        <div className="dlc-card__confirm" role="group" aria-label="Confirm DLC fix download">
          <p>
            Download <code>{status.assetName}</code> from{" "}
            <code>github.com/{status.sourceRepository}</code> using release{" "}
            <code>{status.releaseTag}</code>? Sobia verifies the pinned SHA-256, stores{" "}
            <code>larp_runtime.dll</code> in its own app-data folder, then sets{" "}
            <code>LARP_RUNTIME_DLL</code> in lmb.toml. The DLL is unsigned GPL-3.0-or-later
            community software, not provided by LMB, Rockstar, or Sobia. You will need to restart
            LMB; this change is saved with a backup like other settings.
          </p>
          <div className="dlc-card__confirm-actions">
            <button
              ref={cancelRef}
              type="button"
              className="button button--quiet"
              disabled={busy}
              onClick={() => setConfirmDownload(false)}
            >
              Cancel
            </button>
            <button
              type="button"
              className="button button--primary"
              disabled={busy || disabled}
              onClick={() => void downloadAndEnable()}
            >
              <Download size={14} aria-hidden="true" />
              Download and enable
            </button>
          </div>
        </div>
      )}

      <div className="dlc-card__footer">
        <span className="dlc-card__upstream">
          <ExternalLink size={12} aria-hidden="true" />
          {status?.releaseUrl ?? "https://github.com/nevardasilva/lmb-truekeys-bridge/releases"}
        </span>
        <div className="dlc-card__actions">
          {status?.foreignOverride && (
            <span className="dlc-card__readonly">
              Using another runtime loader; no actions available.
            </span>
          )}
          {!status?.foreignOverride && disabled && readOnlyReason && (
            <span className="dlc-card__readonly">{readOnlyReason}</span>
          )}
          {status && !status.foreignOverride && (
            <>
              {status.active ? (
                <button
                  type="button"
                  className="button button--quiet"
                  disabled={locked}
                  onClick={() => void disable()}
                >
                  {working === "disabling" ? (
                    <LoaderCircle size={14} className="spin" aria-hidden="true" />
                  ) : (
                    <PackageX size={14} aria-hidden="true" />
                  )}
                  {working === "disabling" ? "Disabling…" : "Disable DLC fix"}
                </button>
              ) : (
                <button
                  type="button"
                  className="button button--primary"
                  disabled={locked}
                  onClick={() => {
                    if (freshDownload) {
                      confirmReturnFocus.current = document.activeElement as HTMLElement | null;
                      setConfirmDownload(true);
                    } else void downloadAndEnable();
                  }}
                >
                  {working ? (
                    <LoaderCircle size={14} className="spin" aria-hidden="true" />
                  ) : (
                    <Download size={14} aria-hidden="true" />
                  )}
                  {working === "downloading" || working === "enabling"
                    ? "Downloading and verifying…"
                    : freshDownload
                      ? "Download DLC fix…"
                      : "Enable downloaded DLC fix"}
                </button>
              )}
              {status.dllReady && !status.active && (
                <span className="dlc-card__readonly">
                  Verified DLL cached; enabling makes no network request.
                </span>
              )}
            </>
          )}
        </div>
      </div>
    </section>
  );
}
