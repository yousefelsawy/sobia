import { CheckCircle2, Download, LoaderCircle, RefreshCw, ShieldCheck, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import type { Bridge } from "../lib/bridge";
import { errorMessage } from "../lib/bridge";
import type { StagedUpdate, UpdateCandidate, UpdateStatus } from "../lib/types";
import { useModalFocusTrap } from "../lib/useModalFocusTrap";

interface UpdateDialogProps {
  bridge: Bridge;
  lmbVersion: string | null;
  onClose: () => void;
}

/**
 * Explicit, signature-verified Sobia updates. This dialog has no access to an
 * LMB install path: updating the launcher never updates or rewrites LMB.
 */
export function UpdateDialog({ bridge, lmbVersion, onClose }: UpdateDialogProps) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const installRef = useRef<HTMLButtonElement>(null);
  const cancelInstallRef = useRef<HTMLButtonElement>(null);
  useModalFocusTrap(dialogRef, () => {
    if (busy === null) onClose();
  });
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [appVersion, setAppVersion] = useState("…");
  const [checking, setChecking] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [staged, setStaged] = useState<StagedUpdate | null>(null);
  const [busy, setBusy] = useState<"downloading" | "installing" | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [installed, setInstalled] = useState(false);

  useEffect(() => {
    if (staged && !installed && !confirming) installRef.current?.focus();
  }, [staged, installed, confirming]);

  useEffect(() => {
    if (confirming) cancelInstallRef.current?.focus();
  }, [confirming]);

  const check = async () => {
    setChecking(true);
    setError(null);
    setStatus(null);
    setStaged(null);
    setInstalled(false);
    setConfirming(false);
    try {
      setStatus(await bridge.checkForUpdate());
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setChecking(false);
    }
  };

  useEffect(() => {
    let cancelled = false;
    void bridge
      .appInfo()
      .then((info) => {
        if (!cancelled) setAppVersion(info.version);
      })
      .catch(() => undefined);
    void bridge
      .checkForUpdate()
      .then((next) => {
        if (!cancelled) setStatus(next);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(errorMessage(reason));
      })
      .finally(() => {
        if (!cancelled) setChecking(false);
      });
    return () => {
      cancelled = true;
    };
  }, [bridge]);

  const download = async (candidate: UpdateCandidate) => {
    setBusy("downloading");
    setError(null);
    try {
      setStaged(await bridge.downloadUpdate(candidate));
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setBusy(null);
    }
  };

  const install = async (candidate: UpdateCandidate) => {
    setConfirming(false);
    setBusy("installing");
    setError(null);
    try {
      await bridge.installUpdate(candidate);
      setInstalled(true);
      dialogRef.current?.focus();
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setBusy(null);
    }
  };

  const canClose = busy === null;
  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && canClose) onClose();
      }}
    >
      <div
        ref={dialogRef}
        className="update-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="update-title"
        aria-describedby="update-description"
        tabIndex={-1}
      >
        <div className="update-dialog__head">
          <span className="update-dialog__icon" aria-hidden="true">
            <RefreshCw size={19} />
          </span>
          <div>
            <div className="eyebrow">SOBIA RELEASES</div>
            <h2 id="update-title">Update Sobia</h2>
          </div>
          <button
            type="button"
            className="toast__close"
            onClick={onClose}
            disabled={!canClose}
            aria-label="Close updates"
          >
            <X size={16} aria-hidden="true" />
          </button>
        </div>
        <p id="update-description" className="update-dialog__lead">
          Sobia updates only the launcher. It never updates, migrates, or rewrites LMB or its
          settings. After an update, an older or unknown LMB version stays read-only until the
          compatibility contract supports it.
        </p>
        <div className="update-dialog__versions">
          <span>
            Sobia <strong>{appVersion}</strong>
          </span>
          <span>
            LMB <strong>{lmbVersion ?? "not detected"}</strong>
          </span>
        </div>

        {checking && (
          <div className="update-dialog__state" role="status">
            <LoaderCircle size={16} className="spin" aria-hidden="true" />
            Checking signed GitHub releases…
          </div>
        )}
        {!checking && status?.state === "unavailable" && (
          <div className="update-dialog__state">
            <strong>No update is available from here yet.</strong>
            <span>{status.reason.message}</span>
          </div>
        )}
        {!checking && status?.state === "upToDate" && (
          <div className="update-dialog__state is-good" role="status">
            <CheckCircle2 size={17} aria-hidden="true" />
            <div>
              <strong>Sobia is up to date.</strong>
              <span>
                This build is {status.currentVersion}; the newest published release is{" "}
                {status.latestVersion}.
              </span>
            </div>
          </div>
        )}
        {!checking && status?.state === "available" && (
          <div className="update-dialog__release">
            <div>
              <span className="eyebrow">RELEASE {status.candidate.tag}</span>
              <strong>Sobia {status.candidate.version} is available</strong>
              <span>
                Signed installer · {Math.ceil(status.candidate.size / 1_048_576)} MB · SHA-256
                verified before installation
              </span>
            </div>
            {!staged && !installed && (
              <button
                type="button"
                className="button button--primary"
                disabled={busy !== null}
                onClick={() => void download(status.candidate)}
              >
                {busy === "downloading" ? (
                  <LoaderCircle size={15} className="spin" aria-hidden="true" />
                ) : (
                  <Download size={15} aria-hidden="true" />
                )}
                {busy === "downloading" ? "Downloading and verifying…" : "Download update"}
              </button>
            )}
          </div>
        )}
        {staged && !installed && status?.state === "available" && (
          <div className="update-dialog__ready" role="status">
            <ShieldCheck size={18} aria-hidden="true" />
            <div>
              <strong>Download verified.</strong>
              <span>
                Signing key and SHA-256 matched {staged.candidate.asset}. The installer has not run
                yet.
              </span>
            </div>
          </div>
        )}
        {staged &&
          !confirming &&
          !installed &&
          busy !== "installing" &&
          status?.state === "available" && (
            <button
              ref={installRef}
              type="button"
              className="button button--primary update-dialog__install"
              onClick={() => setConfirming(true)}
            >
              Install Sobia update…
            </button>
          )}
        {confirming && staged && !installed && status?.state === "available" && (
          <div className="update-dialog__confirm" role="group" aria-label="Confirm update install">
            <p>
              Start the signed Sobia installer? It may close Sobia while updating only the launcher.
              Your LMB files are not changed.
            </p>
            <div>
              <button
                ref={cancelInstallRef}
                type="button"
                className="button button--quiet"
                disabled={busy !== null}
                onClick={() => {
                  setConfirming(false);
                  window.setTimeout(() => installRef.current?.focus(), 0);
                }}
              >
                Cancel
              </button>
              <button
                type="button"
                className="button button--primary"
                disabled={busy !== null}
                onClick={() => void install(status.candidate)}
              >
                {busy === "installing" ? "Starting installer…" : "Run installer"}
              </button>
            </div>
          </div>
        )}
        {installed && (
          <div className="update-dialog__state is-good" role="status">
            <CheckCircle2 size={17} aria-hidden="true" />
            <div>
              <strong>The Sobia installer was started.</strong>
              <span>Finish it there, then reopen Sobia. LMB remains exactly as it was.</span>
            </div>
          </div>
        )}
        {error && (
          <div className="update-dialog__error" role="alert">
            {error}
          </div>
        )}
        <div className="update-dialog__foot">
          <button
            type="button"
            className="button button--quiet"
            disabled={!canClose || checking}
            onClick={() => void check()}
          >
            <RefreshCw size={13} aria-hidden="true" />
            Check again
          </button>
          <button
            type="button"
            className="button button--quiet"
            disabled={!canClose}
            onClick={onClose}
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
