import {
  Gauge,
  Layers,
  LoaderCircle,
  Monitor,
  Pin,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Sun,
} from "lucide-react";

import { displayValue } from "../lib/format";
import type { HdrDisplayInfo, HdrSummary, JsonValue, SettingView } from "../lib/types";
import { SettingControl } from "./SettingControl";

interface HdrStudioProps {
  hdr: HdrSummary;
  settings: SettingView[];
  peakSetting: SettingView | null;
  displayPeak: HdrDisplayInfo | null;
  detectingPeak: boolean;
  peakError: string | null;
  disabled: boolean;
  selectedSettingId: string | null;
  spotlightSettingId?: string | null;
  onInspect: (setting: SettingView) => void;
  onChange: (setting: SettingView, value: JsonValue) => void;
  onReset: () => void;
  onClearLegacyHud: () => void;
  onRefreshPeak: () => void;
}

const FIELD_IDS = ["hdr.scene-paper-white", "hdr.black-floor"];

export function HdrStudio({
  hdr,
  settings,
  peakSetting,
  displayPeak,
  detectingPeak,
  peakError,
  disabled,
  selectedSettingId,
  spotlightSettingId = null,
  onInspect,
  onChange,
  onReset,
  onClearLegacyHud,
  onRefreshPeak,
}: HdrStudioProps) {
  const ordered = FIELD_IDS.map((id) => settings.find((setting) => setting.id === id)).filter(
    (setting): setting is SettingView => setting !== undefined,
  );
  if (ordered.length !== 2) return null;
  const lanes = peakSetting ? [...ordered, peakSetting] : ordered;

  return (
    <section className="hdr-studio" aria-labelledby="hdr-studio-title">
      <div className="hdr-studio__halo" aria-hidden="true" />
      <div className="hdr-studio__head">
        <div>
          <div className="hdr-kicker">
            <Sparkles size={14} aria-hidden="true" />
            Independent startup luminance
          </div>
          <h2 id="hdr-studio-title">Keep scene paper white steady.</h2>
          <p>
            Pin the scene paper white and near-black floor as startup overrides. Peak brightness is
            captured from your main display and stored as LMB's highlight target. Sobia does not
            change HUD brightness.
          </p>
        </div>
        <div
          className={`hdr-split-state${hdr.overridesActive ? " is-active" : ""}`}
          title="Sobia reads these overrides at the next LMB launch"
        >
          <span className="status-dot" aria-hidden="true" />
          <span>{hdr.overridesActive ? "Startup overrides pinned" : "Using LMB fallback"}</span>
        </div>
      </div>

      <div className="hdr-lanes">
        {lanes.map((setting, index) => (
          <HdrLane
            key={setting.id}
            setting={setting}
            hdr={hdr}
            index={index}
            displayPeak={displayPeak}
            detectingPeak={detectingPeak}
            peakError={peakError}
            disabled={disabled}
            selected={selectedSettingId === setting.id}
            spotlight={spotlightSettingId === setting.id}
            onInspect={onInspect}
            onChange={onChange}
            onRefreshPeak={onRefreshPeak}
          />
        ))}
      </div>

      <div className="hdr-studio__foot">
        <div className="hdr-notes">
          {hdr.notes.map((note) => (
            <p key={note}>{note}</p>
          ))}
        </div>
        {hdr.overridesActive && (
          <button
            type="button"
            className="button button--quiet hdr-reset"
            disabled={disabled}
            onClick={onReset}
          >
            <RotateCcw size={14} aria-hidden="true" />
            Remove startup overrides
          </button>
        )}
      </div>
      {hdr.hudOverridden && (
        <div className="hdr-legacy-override" role="note">
          <p>
            <strong>Legacy HUD brightness override found.</strong> Sobia no longer manages HUD paper
            white. An older override is still present in <code>lmb.toml</code>; clearing it lets LMB
            use its own HUD brightness setting again.
          </p>
          <button
            type="button"
            className="button button--quiet"
            disabled={disabled}
            onClick={onClearLegacyHud}
          >
            <RotateCcw size={14} aria-hidden="true" />
            Clear legacy HUD override
          </button>
        </div>
      )}
    </section>
  );
}

interface HdrLaneProps {
  setting: SettingView;
  hdr: HdrSummary;
  index: number;
  displayPeak: HdrDisplayInfo | null;
  detectingPeak: boolean;
  peakError: string | null;
  disabled: boolean;
  selected: boolean;
  spotlight: boolean;
  onInspect: (setting: SettingView) => void;
  onChange: (setting: SettingView, value: JsonValue) => void;
  onRefreshPeak: () => void;
}

function HdrLane({
  setting,
  hdr,
  index,
  displayPeak,
  detectingPeak,
  peakError,
  disabled,
  selected,
  spotlight,
  onInspect,
  onChange,
  onRefreshPeak,
}: HdrLaneProps) {
  const labelId = `hdr-label-${index}`;
  const descriptionId = `hdr-description-${index}`;
  const isHud = setting.id === "hdr.hud-paper-white";
  const isScene = setting.id === "hdr.scene-paper-white";
  const isPeak = setting.id === "display.hdr_peak_nits";
  const numeric = typeof setting.value === "number" ? setting.value : 0;
  const isFloor = setting.id === "hdr.black-floor";
  const overridden = isHud
    ? hdr.hudOverridden
    : isScene
      ? hdr.sceneOverridden
      : hdr.blackFloorOverridden;
  const maximum = isFloor ? 1 : isPeak ? 5000 : 500;
  const percentage = Math.max(2, Math.min(100, (numeric / maximum) * 100));
  const Icon = isHud ? Sun : isScene ? Monitor : isFloor ? Layers : Gauge;
  const captured = Boolean(
    isPeak &&
    displayPeak?.hdrActive &&
    displayPeak.peakNits !== null &&
    displayPeak.peakNits === numeric,
  );
  const pinned = isPeak ? captured || setting.modified : overridden;
  const tag = isPeak
    ? captured
      ? "Captured · display"
      : setting.modified
        ? "Custom target"
        : "Auto · display"
    : overridden
      ? "Pinned override"
      : isFloor
        ? "Default · 0"
        : "LMB fallback";

  return (
    <article
      className={`hdr-lane${selected ? " is-selected" : ""}${pinned ? " is-pinned" : ""}${spotlight ? " is-spotlight" : ""}`}
      data-setting-id={setting.id}
      onMouseEnter={() => onInspect(setting)}
      onFocusCapture={() => onInspect(setting)}
    >
      <div className="hdr-lane__top">
        <span className="hdr-lane__icon" aria-hidden="true">
          <Icon size={16} />
        </span>
        <span id={labelId} className="hdr-lane__label">
          {setting.label}
        </span>
        <span className={`hdr-lane__tag${pinned ? " is-pinned" : ""}`}>
          {pinned && <Pin size={11} aria-hidden="true" />}
          {tag}
        </span>
      </div>
      <div className="hdr-lane__reading">
        <strong>{isFloor ? numeric.toFixed(3) : displayValue(setting).replace(" nits", "")}</strong>
        {!isFloor && <span>nits</span>}
      </div>
      <div className="hdr-meter" aria-hidden="true">
        <span style={{ width: `${percentage}%` }} />
      </div>
      <div className="hdr-lane__control">
        <SettingControl
          key={setting.id}
          setting={setting}
          labelId={labelId}
          descriptionId={descriptionId}
          disabled={disabled}
          onChange={(value) => onChange(setting, value)}
        />
      </div>
      <p id={descriptionId} className="hdr-lane__description">
        {setting.description}
      </p>
      {isPeak && (
        <div className="hdr-detect">
          <span className="hdr-detect__status" role="status" aria-live="polite">
            {detectingPeak ? (
              <>
                <LoaderCircle size={12} className="spin" aria-hidden="true" />
                Reading main display…
              </>
            ) : peakError ? (
              <>Couldn’t read main display. {peakError}</>
            ) : displayPeak?.hdrActive && displayPeak.peakNits !== null ? (
              <>
                Main display reports <strong>{displayPeak.peakNits} nits</strong> while HDR is on.
              </>
            ) : displayPeak ? (
              <>Windows HDR is off. Peak is captured automatically while HDR is active.</>
            ) : (
              <>Waiting for the main display’s HDR report.</>
            )}
          </span>
          <button
            type="button"
            className="hdr-detect__refresh"
            onClick={onRefreshPeak}
            disabled={disabled || detectingPeak}
            title={
              displayPeak && !displayPeak.hdrActive
                ? "Windows only reports reliable HDR peak luminance while HDR is active"
                : "Read the main display again and capture its HDR peak"
            }
          >
            <RefreshCw size={11} aria-hidden="true" />
            Refresh from display
          </button>
        </div>
      )}
    </article>
  );
}
