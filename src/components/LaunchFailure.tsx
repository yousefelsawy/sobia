import { ChevronDown, ChevronUp, FileText, LoaderCircle, TriangleAlert, X } from "lucide-react";
import { useState } from "react";

import type { LaunchLogExcerpt } from "../lib/types";

interface LaunchFailureProps {
  message: string;
  log: LaunchLogExcerpt | null;
  loadingLog: boolean;
  onLoadLog: () => void;
  onDismiss: () => void;
}

export function LaunchFailure({
  message,
  log,
  loadingLog,
  onLoadLog,
  onDismiss,
}: LaunchFailureProps) {
  const [open, setOpen] = useState(false);

  const toggleLog = () => {
    const next = !open;
    setOpen(next);
    if (next && !log && !loadingLog) onLoadLog();
  };

  return (
    <section className="launch-failure" role="alert" aria-label="Launch problem">
      <div className="launch-failure__head">
        <span className="launch-failure__icon" aria-hidden="true">
          <TriangleAlert size={18} />
        </span>
        <div className="launch-failure__copy">
          <h2>Launch needs attention.</h2>
          <p>{message}</p>
        </div>
        <div className="launch-failure__actions">
          <button
            type="button"
            className="button button--tiny"
            aria-expanded={open}
            onClick={toggleLog}
          >
            <FileText size={12} aria-hidden="true" />
            {open ? "Hide log excerpt" : "Show log excerpt"}
            {open ? (
              <ChevronUp size={12} aria-hidden="true" />
            ) : (
              <ChevronDown size={12} aria-hidden="true" />
            )}
          </button>
          <button
            type="button"
            className="launch-failure__dismiss"
            aria-label="Dismiss launch problem"
            onClick={onDismiss}
          >
            <X size={15} aria-hidden="true" />
          </button>
        </div>
      </div>
      {open && (
        <div className="launch-failure__log">
          {loadingLog ? (
            <p className="launch-failure__log-status" role="status">
              <LoaderCircle size={13} className="spin" aria-hidden="true" />
              Reading the newest LMB log…
            </p>
          ) : log ? (
            <>
              <div className="launch-failure__file">
                <FileText size={12} aria-hidden="true" />
                <code>{log.file}</code>
                <span>latest lines shown · local only · never uploaded</span>
              </div>
              <pre tabIndex={0} aria-label={`Log excerpt from ${log.file}`}>
                {log.content}
              </pre>
            </>
          ) : (
            <p className="launch-failure__log-status">
              No launch log excerpt was found yet. LMB may have written its diagnostic to a dialog
              or a file outside its log folders.
            </p>
          )}
        </div>
      )}
    </section>
  );
}
