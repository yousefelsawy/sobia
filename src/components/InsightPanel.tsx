import { Info, LockKeyhole, RotateCcw, ShieldCheck, Sparkles } from "lucide-react";

import { formatBaselineValue, formatCurrentValue, whenLabel } from "../lib/format";
import type { SettingsPage, SettingsSnapshot, SettingView, ViewId } from "../lib/types";

interface InsightPanelProps {
  snapshot: SettingsSnapshot;
  view: ViewId;
  page: SettingsPage | null;
  activeSetting: SettingView | null;
  busy: boolean;
  onRevertSetting: (setting: SettingView) => void;
}

export function InsightPanel({
  snapshot,
  view,
  page,
  activeSetting,
  busy,
  onRevertSetting,
}: InsightPanelProps) {
  if (activeSetting) {
    return (
      <aside className="insight-panel" aria-label="Selected setting details">
        <div className="insight-panel__eyebrow">
          <Info size={14} aria-hidden="true" />
          SETTING DETAILS
        </div>
        <h2 className="insight-panel__title">{activeSetting.label}</h2>
        <p className="insight-panel__body">{activeSetting.description}</p>
        <div className="insight-facts">
          <div>
            <span className="fact-label">Current</span>
            <span className="fact-value">{formatCurrentValue(activeSetting)}</span>
          </div>
          <div>
            <span className="fact-label">Baseline</span>
            <span className="fact-value fact-value--quiet">
              {formatBaselineValue(activeSetting)}
            </span>
          </div>
          <div>
            <span className="fact-label">Source</span>
            <span className="fact-value fact-value--quiet">{activeSetting.source}</span>
          </div>
          {whenLabel(activeSetting) && (
            <div>
              <span className="fact-label">Timing</span>
              <span className="fact-value fact-value--quiet">{whenLabel(activeSetting)}</span>
            </div>
          )}
          {activeSetting.presetOwned && (
            <div>
              <span className="fact-label">Owned by</span>
              <span className="fact-value fact-value--quiet">Quality preset</span>
            </div>
          )}
        </div>
        {activeSetting.modified && (
          <>
            <div className="insight-rule" />
            <p className="insight-panel__body">
              This differs from the {snapshot.baseline.presetName} baseline. Reverting restores{" "}
              <strong>{formatBaselineValue(activeSetting)}</strong>.
            </p>
            <button
              type="button"
              className="button button--quiet insight-revert"
              disabled={busy || !snapshot.editable || snapshot.locked}
              onClick={() => onRevertSetting(activeSetting)}
            >
              <RotateCcw size={14} aria-hidden="true" />
              Revert to baseline
            </button>
          </>
        )}
        {!activeSetting.modified && activeSetting.kind !== "readOnly" && (
          <p className="insight-panel__hint">
            This matches the baseline. Change it here whenever you want; Sobia writes only the value
            you touch.
          </p>
        )}
        {activeSetting.kind === "readOnly" && (
          <p className="insight-panel__hint">
            Sobia keeps this value in the file untouched. To change it, use LMB itself or a text
            editor you trust.
          </p>
        )}
      </aside>
    );
  }

  if (view === "overview") {
    return (
      <aside className="insight-panel" aria-label="About your setup">
        <div className="insight-panel__eyebrow">
          <ShieldCheck size={14} aria-hidden="true" />
          SAFE BY DESIGN
        </div>
        <h2 className="insight-panel__title">Your settings stay yours.</h2>
        <p className="insight-panel__body">
          Sobia is a separate front end for the LMB you already have. It edits the shared{" "}
          <code>lmb.toml</code> only when you change something.
        </p>
        <ul className="insight-list">
          <li>Preserves comments, ordering, and values it doesn’t map.</li>
          <li>Takes LMB’s own start lock and refuses concurrent edits.</li>
          <li>Keeps a recovery copy outside your LMB folder.</li>
          <li>Launches only through LMB’s official headless path.</li>
        </ul>
        <div className="insight-rule" />
        <div className="insight-panel__eyebrow">
          <Sparkles size={14} aria-hidden="true" />
          CURRENT BASELINE
        </div>
        <p className="insight-panel__body">{snapshot.baseline.summary}</p>
        <p className="insight-panel__hint">
          Quality settings compare with the preset. Personal settings compare with LMB defaults.
        </p>
      </aside>
    );
  }

  if (view === "appearance") {
    return (
      <aside className="insight-panel" aria-label="About appearance">
        <div className="insight-panel__eyebrow">
          <Sparkles size={14} aria-hidden="true" />
          YOUR SPACE
        </div>
        <h2 className="insight-panel__title">A palette that stays local.</h2>
        <p className="insight-panel__body">
          Themes are stored on this PC, separately from <code>lmb.toml</code>. They never change how
          the game looks.
        </p>
        <ul className="insight-list">
          <li>Four base colors generate the full token set.</li>
          <li>Contrast is checked before saving a custom palette.</li>
          <li>Reduced motion follows Windows unless you override it.</li>
        </ul>
      </aside>
    );
  }

  if (view === "changed") {
    return (
      <aside className="insight-panel" aria-label="About the changed baseline">
        <div className="insight-panel__eyebrow">
          <Info size={14} aria-hidden="true" />
          READING THIS VIEW
        </div>
        <h2 className="insight-panel__title">One baseline, clearly named.</h2>
        <p className="insight-panel__body">
          <strong>{snapshot.baseline.summary}</strong>
        </p>
        <p className="insight-panel__body">
          Preset-owned quality values use the selected preset as their home. Personal choices such
          as HDR, controls, and HUD preferences use LMB’s own defaults.
        </p>
        <div className="insight-rule" />
        <p className="insight-panel__body">
          Reverting writes the baseline back through the same validated, locked path as any other
          edit. Your comments and unknown keys stay where they are.
        </p>
      </aside>
    );
  }

  if (view === "display") {
    return (
      <aside className="insight-panel" aria-label="HDR notes">
        <div className="insight-panel__eyebrow">
          <Info size={14} aria-hidden="true" />
          HDR NOTES
        </div>
        <h2 className="insight-panel__title">
          {snapshot.hdr.enabled ? "HDR at a glance." : "HDR is currently off."}
        </h2>
        <p className="insight-panel__body">
          {snapshot.hdr.overridesActive
            ? `Sobia has pinned scene paper white at ${snapshot.hdr.scenePaperWhite} nits and black floor at ${snapshot.hdr.blackFloor.toFixed(3)}.`
            : "LMB owns HDR brightness. Sobia only adjusts scene paper white, black floor, and peak target when you ask."}
        </p>
        <ul className="insight-list">
          {snapshot.hdr.notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
        <div className="insight-panel__hint">
          <LockKeyhole size={13} aria-hidden="true" />
          These are start-up targets, not a colorimeter reading of your display.
        </div>
      </aside>
    );
  }

  if (page) {
    const settings = page.sections.flatMap((section) => section.settings);
    const changed = settings.filter((setting) => setting.modified).length;
    return (
      <aside className="insight-panel" aria-label={`About ${page.title}`}>
        <div className="insight-panel__eyebrow">
          <Info size={14} aria-hidden="true" />
          ABOUT THIS PAGE
        </div>
        <h2 className="insight-panel__title">{page.title}</h2>
        <p className="insight-panel__body">{page.subtitle}</p>
        <div className="insight-facts">
          <div>
            <span className="fact-label">Settings</span>
            <span className="fact-value">{settings.length}</span>
          </div>
          <div>
            <span className="fact-label">Changed here</span>
            <span className="fact-value">{changed}</span>
          </div>
          <div>
            <span className="fact-label">Baseline</span>
            <span className="fact-value fact-value--quiet">{snapshot.baseline.presetName}</span>
          </div>
        </div>
        <div className="insight-panel__hint">
          <Info size={13} aria-hidden="true" />
          Point at any setting to read its full explanation here.
        </div>
      </aside>
    );
  }

  return null;
}
