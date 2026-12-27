import { Layers, Pin, RotateCcw, Sparkles, Sun, Monitor } from "lucide-react";

import { displayValue } from "../lib/format";
import type { HdrSummary, JsonValue, SettingView } from "../lib/types";
import { SettingControl } from "./SettingControl";

interface HdrStudioProps {
  hdr: HdrSummary;
  settings: SettingView[];
  disabled: boolean;
  selectedSettingId: string | null;
  onInspect: (setting: SettingView) => void;
  onChange: (setting: SettingView, value: JsonValue) => void;
  onReset: () => void;
}

const FIELD_IDS = ["hdr.hud-paper-white", "hdr.scene-paper-white", "hdr.black-floor"];

export function HdrStudio({
  hdr,
  settings,
  disabled,
  selectedSettingId,
  onInspect,
  onChange,
  onReset,
}: HdrStudioProps) {
  const ordered = FIELD_IDS.map((id) => settings.find((setting) => setting.id === id)).filter(
    (setting): setting is SettingView => setting !== undefined,
  );
  if (ordered.length !== 3) return null;

  return (
    <section className="hdr-studio" aria-labelledby="hdr-studio-title">
      <div className="hdr-studio__halo" aria-hidden="true" />
      <div className="hdr-studio__head">
        <div>
          <div className="hdr-kicker">
            <Sparkles size={14} aria-hidden="true" />
            Independent startup luminance
          </div>
          <h2 id="hdr-studio-title">The HUD shouldn’t drag the scene with it.</h2>
          <p>
            These three values are stored as start-up overrides. Pin a comfortable HUD, leave the
            scene where it belongs, and keep near-black cleanup at zero.
          </p>
        </div>
        <div
          className={`hdr-split-state${hdr.overridesActive ? " is-active" : ""}`}
          title="Sobia reads these overrides at the next LMB launch"
        >
          <span className="status-dot" aria-hidden="true" />
          <span>{hdr.overridesActive ? "Startup split pinned" : "Using LMB fallback"}</span>
        </div>
      </div>

      <div className="hdr-lanes">
        {ordered.map((setting, index) => (
          <HdrLane
            key={setting.id}
            setting={setting}
            hdr={hdr}
            index={index}
            disabled={disabled}
            selected={selectedSettingId === setting.id}
            onInspect={onInspect}
            onChange={onChange}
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
    </section>
  );
}

interface HdrLaneProps {
  setting: SettingView;
  hdr: HdrSummary;
  index: number;
  disabled: boolean;
  selected: boolean;
  onInspect: (setting: SettingView) => void;
  onChange: (setting: SettingView, value: JsonValue) => void;
}

function HdrLane({ setting, hdr, index, disabled, selected, onInspect, onChange }: HdrLaneProps) {
  const labelId = `hdr-label-${index}`;
  const descriptionId = `hdr-description-${index}`;
  const isHud = setting.id === "hdr.hud-paper-white";
  const isScene = setting.id === "hdr.scene-paper-white";
  const numeric = typeof setting.value === "number" ? setting.value : 0;
  const isFloor = setting.id === "hdr.black-floor";
  const overridden = isHud
    ? hdr.hudOverridden
    : isScene
      ? hdr.sceneOverridden
      : hdr.blackFloorOverridden;
  const maximum = isFloor ? 1 : 500;
  const percentage = Math.max(2, Math.min(100, (numeric / maximum) * 100));
  const Icon = isHud ? Sun : isScene ? Monitor : Layers;
  const tag = overridden ? "Pinned override" : isFloor ? "Default · 0" : "LMB fallback";

  return (
    <article
      className={`hdr-lane${selected ? " is-selected" : ""}${overridden ? " is-pinned" : ""}`}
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
        <span className={`hdr-lane__tag${overridden ? " is-pinned" : ""}`}>
          {overridden && <Pin size={11} aria-hidden="true" />}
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
          key={`${setting.id}:${JSON.stringify(setting.value)}`}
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
    </article>
  );
}
