import { ArrowLeft, Check, RotateCcw, Sparkles } from "lucide-react";

import { formatBaselineValue, formatCurrentValue } from "../lib/format";
import type { SettingsSnapshot, SettingView, ViewId } from "../lib/types";

interface ChangedPageProps {
  snapshot: SettingsSnapshot;
  busy: boolean;
  onNavigate: (view: ViewId) => void;
  onInspect: (setting: SettingView) => void;
  onRevertSettings: (settings: SettingView[], context: string) => void;
}

export function ChangedPage({
  snapshot,
  busy,
  onNavigate,
  onInspect,
  onRevertSettings,
}: ChangedPageProps) {
  const groups = snapshot.pages
    .map((page) => ({
      page,
      changed: page.sections
        .flatMap((section) => section.settings)
        .filter((setting) => setting.modified),
    }))
    .filter((group) => group.changed.length > 0);
  const changed = groups.flatMap((group) => group.changed);
  const disabled = busy || !snapshot.editable || snapshot.locked;

  if (changed.length === 0) {
    return (
      <div className="page changed-page">
        <div className="eyebrow">CHANGED</div>
        <div className="empty-state">
          <span className="empty-state__icon" aria-hidden="true">
            <Check size={28} />
          </span>
          <h1>Nothing is drifting from the baseline.</h1>
          <p>
            Every mapped setting matches <strong>{snapshot.baseline.summary}</strong> right now.
            When you change something, it will show up here with the old and new values.
          </p>
          <button
            type="button"
            className="button button--quiet"
            onClick={() => onNavigate("overview")}
          >
            <ArrowLeft size={15} aria-hidden="true" />
            Back to overview
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="page changed-page">
      <div className="page-heading">
        <div>
          <div className="eyebrow">CHANGED</div>
          <h1>What’s different from the baseline.</h1>
          <p className="page-subtitle">
            Compared with <strong>{snapshot.baseline.summary}</strong>. Quality preset values and
            personal defaults each reset to the right owner.
          </p>
        </div>
        <div className="page-heading__meta">
          <span className="changed-total">
            <Sparkles size={14} aria-hidden="true" />
            {changed.length} {changed.length === 1 ? "change" : "changes"}
          </span>
          <button
            type="button"
            className="button button--quiet"
            disabled={disabled}
            onClick={() => onRevertSettings(changed, "all changed settings")}
          >
            <RotateCcw size={14} aria-hidden="true" />
            Revert all
          </button>
        </div>
      </div>

      <div className="changed-groups">
        {groups.map(({ page, changed: pageChanges }) => (
          <section className="changed-group" key={page.id} aria-labelledby={`changed-${page.id}`}>
            <div className="changed-group__head">
              <h2 id={`changed-${page.id}`}>{page.title}</h2>
              <span className="mini-count">{pageChanges.length}</span>
              <button
                type="button"
                className="text-button"
                onClick={() => onNavigate(page.id as ViewId)}
              >
                Open page
              </button>
            </div>
            <div className="changed-list">
              {pageChanges.map((setting) => (
                <div
                  className="changed-row"
                  key={setting.id}
                  onMouseEnter={() => onInspect(setting)}
                  onFocusCapture={() => onInspect(setting)}
                >
                  <div className="changed-row__copy">
                    <span className="changed-row__label">{setting.label}</span>
                    <span className="changed-row__compare">
                      <span className="was">{formatBaselineValue(setting)}</span>
                      <span className="arrow" aria-hidden="true">
                        →
                      </span>
                      <span className="now">{formatCurrentValue(setting)}</span>
                    </span>
                  </div>
                  <button
                    type="button"
                    className="button button--tiny"
                    disabled={disabled}
                    onClick={() => onRevertSettings([setting], setting.label)}
                    aria-label={`Revert ${setting.label} to baseline`}
                  >
                    Revert
                  </button>
                </div>
              ))}
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
