import { Minus, Plus } from "lucide-react";
import { useRef, useState, type KeyboardEvent } from "react";

import { displayValue } from "../lib/format";
import type { JsonValue, SettingView } from "../lib/types";

interface SettingControlProps {
  setting: SettingView;
  labelId: string;
  descriptionId: string;
  disabled: boolean;
  onChange: (value: JsonValue) => void;
}

function numberOf(value: JsonValue): number | null {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  return null;
}

function draftFromValue(value: JsonValue): string {
  return typeof value === "number" ? String(value) : "";
}

export function SettingControl({
  setting,
  labelId,
  descriptionId,
  disabled,
  onChange,
}: SettingControlProps) {
  const blocked = disabled || !setting.editable;

  if (setting.kind === "boolean" && setting.value === null) {
    return (
      <div className="control-inline">
        <span className="switch-state">Unset</span>
        <select
          className="field select field--unset"
          aria-labelledby={labelId}
          aria-describedby={descriptionId}
          value=""
          disabled={blocked}
          onChange={(event) => {
            if (event.currentTarget.value === "true") onChange(true);
            if (event.currentTarget.value === "false") onChange(false);
          }}
        >
          <option value="">Engine default (unset)</option>
          <option value="true">On</option>
          <option value="false">Off</option>
        </select>
      </div>
    );
  }

  if (setting.kind === "boolean") {
    const checked = setting.value === true;
    return (
      <div className="control-inline">
        <span className={`switch-state${checked ? " is-on" : ""}`}>{checked ? "On" : "Off"}</span>
        <button
          type="button"
          role="switch"
          aria-checked={checked}
          aria-labelledby={labelId}
          aria-describedby={descriptionId}
          className={`switch${checked ? " is-on" : ""}`}
          disabled={blocked}
          onClick={() => onChange(!checked)}
        >
          <span className="switch__thumb" aria-hidden="true" />
        </button>
      </div>
    );
  }

  if (setting.kind === "select") {
    const textValue = setting.value === null ? "" : String(setting.value);
    const known = setting.options.some((option) => option.value === textValue);
    return (
      <div className="select-wrap">
        <select
          className="field select"
          aria-labelledby={labelId}
          aria-describedby={descriptionId}
          value={textValue}
          disabled={blocked}
          onChange={(event) => {
            const next = event.currentTarget.value;
            onChange(next === "" ? null : next);
          }}
        >
          {(textValue === "" || setting.value === null) && (
            <option value="">{setting.baseline === null ? "Engine default" : "Not set"}</option>
          )}
          {textValue !== "" && !known && <option value={textValue}>Unlisted saved value</option>}
          {setting.options.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
        <span className="select-chevron" aria-hidden="true">
          ▾
        </span>
      </div>
    );
  }

  if (setting.kind === "text") {
    return (
      <DraftTextControl
        setting={setting}
        labelId={labelId}
        descriptionId={descriptionId}
        disabled={blocked}
        onCommit={onChange}
      />
    );
  }

  if (setting.kind === "integer" || setting.kind === "float") {
    return (
      <DraftNumberControl
        setting={setting}
        labelId={labelId}
        descriptionId={descriptionId}
        disabled={blocked}
        onCommit={onChange}
      />
    );
  }

  return (
    <span className="readonly-value" aria-labelledby={labelId}>
      {displayValue(setting)}
    </span>
  );
}

interface DraftControlProps {
  setting: SettingView;
  labelId: string;
  descriptionId: string;
  disabled: boolean;
  onCommit: (value: JsonValue) => void;
}

function DraftTextControl({
  setting,
  labelId,
  descriptionId,
  disabled,
  onCommit,
}: DraftControlProps) {
  const current = setting.value === null ? "" : String(setting.value);
  const [draft, setDraft] = useState(current);
  const [lastCurrent, setLastCurrent] = useState(current);
  const cancelNextBlur = useRef(false);
  if (lastCurrent !== current) {
    setLastCurrent(current);
    setDraft(current);
  }

  const commit = () => {
    if (cancelNextBlur.current) {
      cancelNextBlur.current = false;
      setDraft(current);
      return;
    }
    if (draft === current) return;
    onCommit(draft);
  };

  return (
    <input
      type="text"
      className="field field--text"
      aria-labelledby={labelId}
      aria-describedby={descriptionId}
      value={draft}
      maxLength={1024}
      disabled={disabled}
      spellCheck={false}
      onChange={(event) => setDraft(event.currentTarget.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          event.currentTarget.blur();
        } else if (event.key === "Escape") {
          cancelNextBlur.current = true;
          setDraft(current);
          event.currentTarget.blur();
        }
      }}
    />
  );
}

function DraftNumberControl({
  setting,
  labelId,
  descriptionId,
  disabled,
  onCommit,
}: DraftControlProps) {
  const current = draftFromValue(setting.value);
  const [draft, setDraft] = useState(current);
  const [invalid, setInvalid] = useState(false);
  const [lastCurrent, setLastCurrent] = useState(current);
  const cancelNextBlur = useRef(false);
  const step = setting.step ?? 1;
  if (lastCurrent !== current) {
    setLastCurrent(current);
    setDraft(current);
    setInvalid(false);
  }

  const bounded = (candidate: number): number => {
    const min = setting.min ?? Number.NEGATIVE_INFINITY;
    const max = setting.max ?? Number.POSITIVE_INFINITY;
    const clamped = Math.min(max, Math.max(min, candidate));
    return Number(clamped.toFixed(6));
  };

  const commit = () => {
    if (cancelNextBlur.current) {
      cancelNextBlur.current = false;
      setDraft(current);
      setInvalid(false);
      return;
    }
    const trimmed = draft.trim();
    if (trimmed === "") {
      setDraft(current);
      setInvalid(false);
      return;
    }
    const numeric = Number(trimmed);
    const belowMin = setting.min !== null && numeric < setting.min;
    const aboveMax = setting.max !== null && numeric > setting.max;
    if (!Number.isFinite(numeric) || belowMin || aboveMax) {
      setInvalid(true);
      return;
    }
    setInvalid(false);
    const normalized = setting.kind === "integer" ? Math.round(numeric) : numeric;
    if (normalized === numberOf(setting.value)) {
      setDraft(current);
      return;
    }
    onCommit(normalized);
  };

  const nudge = (direction: 1 | -1) => {
    if (disabled) return;
    setInvalid(false);
    const typed = draft.trim() === "" ? Number.NaN : Number(draft);
    const baseline = Number.isFinite(typed) ? typed : (numberOf(setting.value) ?? 0);
    const next = bounded(baseline + step * direction);
    const normalized = setting.kind === "integer" ? Math.round(next) : next;
    if (normalized === numberOf(setting.value)) {
      setDraft(current);
      return;
    }
    setDraft(String(next));
    onCommit(normalized);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
    } else if (event.key === "Escape") {
      cancelNextBlur.current = true;
      setDraft(current);
      setInvalid(false);
      event.currentTarget.blur();
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      nudge(event.key === "ArrowUp" ? 1 : -1);
    }
  };

  return (
    <div className="number-control">
      <button
        type="button"
        className="stepper"
        aria-label={`Decrease ${setting.label}`}
        disabled={disabled || (setting.min !== null && Number(draft) <= setting.min)}
        onClick={() => nudge(-1)}
      >
        <Minus size={14} aria-hidden="true" />
      </button>
      <div className={`number-field${invalid ? " is-invalid" : ""}`}>
        <input
          type="number"
          aria-labelledby={labelId}
          aria-describedby={descriptionId}
          aria-invalid={invalid || undefined}
          value={draft}
          min={setting.min ?? undefined}
          max={setting.max ?? undefined}
          step={setting.kind === "integer" ? Math.max(1, Math.round(step)) : step}
          inputMode={setting.kind === "integer" ? "numeric" : "decimal"}
          disabled={disabled}
          onChange={(event) => {
            setDraft(event.currentTarget.value);
            setInvalid(false);
          }}
          onBlur={commit}
          onKeyDown={handleKeyDown}
        />
        {setting.unit && <span className="number-unit">{setting.unit}</span>}
      </div>
      <button
        type="button"
        className="stepper"
        aria-label={`Increase ${setting.label}`}
        disabled={disabled || (setting.max !== null && Number(draft) >= setting.max)}
        onClick={() => nudge(1)}
      >
        <Plus size={14} aria-hidden="true" />
      </button>
    </div>
  );
}
