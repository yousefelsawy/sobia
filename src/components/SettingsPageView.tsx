import { ChevronDown, RotateCcw, SlidersHorizontal } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";

import { displayValue, whenLabel } from "../lib/format";
import type { Bridge } from "../lib/bridge";
import type {
  HdrDisplayInfo,
  DlcFixOutcome,
  JsonValue,
  SettingSection,
  SettingsPage,
  SettingsSnapshot,
  SettingView,
} from "../lib/types";
import { HdrStudio } from "./HdrStudio";
import { DlcFixCard } from "./DlcFixCard";
import { LaunchBehaviorCard } from "./LaunchBehaviorCard";
import { RtxHdrCard } from "./RtxHdrCard";
import { SettingControl } from "./SettingControl";

export interface FocusRequest {
  settingId: string;
  nonce: number;
}

function initialCollapsed(
  page: SettingsPage,
  focusRequest: FocusRequest | null,
  showAll: boolean,
): Set<string> {
  const visible = page.sections.filter(
    (section) => !(page.id === "display" && section.id === "hdr-startup"),
  );
  if (showAll) return new Set();
  const open = new Set<string>();
  if (visible[0]) open.add(visible[0].id);
  for (const section of visible) {
    if (
      section.settings.some(
        (setting) => setting.id === "graphics.tree_tessellation" && setting.value === true,
      )
    ) {
      // A safety guardrail must be visible without hunting through folded sections.
      open.add(section.id);
    }
  }
  if (focusRequest) {
    const owner = visible.find((section) =>
      section.settings.some((setting) => setting.id === focusRequest.settingId),
    );
    if (owner) open.add(owner.id);
  }
  return new Set(visible.filter((section) => !open.has(section.id)).map((section) => section.id));
}

interface SettingsPageViewProps {
  bridge: Bridge;
  snapshot: SettingsSnapshot;
  page: SettingsPage;
  busy: boolean;
  displayPeak: HdrDisplayInfo | null;
  detectingPeak: boolean;
  peakError: string | null;
  selectedSettingId: string | null;
  focusRequest: FocusRequest | null;
  showAllSettings: boolean;
  onShowAllSettingsChange: (showAll: boolean) => void;
  onInspect: (setting: SettingView) => void;
  onChange: (setting: SettingView, value: JsonValue) => void;
  onRevertSettings: (settings: SettingView[], context: string) => void;
  onResetHdrOverrides: () => void;
  onClearLegacyHudOverride: () => void;
  onDlcFixApplied: (outcome: DlcFixOutcome, message: string) => void;
  autoCloseOnLaunch: boolean;
  onAutoCloseChange: (enabled: boolean) => void;
  onRefreshPeak: () => void;
}

export function SettingsPageView({
  bridge,
  snapshot,
  page,
  busy,
  displayPeak,
  detectingPeak,
  peakError,
  selectedSettingId,
  focusRequest,
  showAllSettings: showAll,
  onShowAllSettingsChange,
  onInspect,
  onChange,
  onRevertSettings,
  onResetHdrOverrides,
  onClearLegacyHudOverride,
  onDlcFixApplied,
  autoCloseOnLaunch,
  onAutoCloseChange,
  onRefreshPeak,
}: SettingsPageViewProps) {
  const [collapsed, setCollapsed] = useState<Set<string>>(() =>
    initialCollapsed(page, focusRequest, showAll),
  );
  const rootRef = useRef<HTMLDivElement>(null);
  const disabled = busy || !snapshot.editable || snapshot.locked;
  // These controls do not edit lmb.toml, so strict-syntax read-only mode must
  // not hide the memory-saver opt-out or the independent driver control.
  const independentDisabled = busy || snapshot.locked;

  const sections = useMemo(
    () =>
      page.sections
        .filter((section) => !(page.id === "display" && section.id === "hdr-startup"))
        .map((section) =>
          page.id === "display" && section.id === "hdr-output"
            ? {
                ...section,
                settings: section.settings.filter(
                  (setting) => setting.id !== "display.hdr_peak_nits",
                ),
              }
            : section,
        ),
    [page],
  );
  const peakSetting = useMemo(
    () =>
      page.id === "display"
        ? (page.sections
            .filter((section) => section.id === "hdr-output")
            .flatMap((section) => section.settings)
            .find((setting) => setting.id === "display.hdr_peak_nits") ?? null)
        : null,
    [page],
  );
  const hdrSettings = useMemo(
    () =>
      page.sections
        .find((section) => section.id === "hdr-startup")
        ?.settings.slice()
        .sort((left, right) => {
          const order = ["hdr.hud-paper-white", "hdr.scene-paper-white", "hdr.black-floor"];
          return order.indexOf(left.id) - order.indexOf(right.id);
        }) ?? [],
    [page],
  );

  const requestedSettingId = focusRequest?.settingId;
  const requestedNonce = focusRequest?.nonce;
  const requestedPageId = page.id;
  const [spotlightId, setSpotlightId] = useState<string | null>(null);
  useEffect(() => {
    if (!requestedSettingId || !requestedNonce) return;
    const root = document.documentElement;
    const prefersReduced =
      root.dataset.reducedMotion === "true" ||
      (root.dataset.reducedMotion !== "false" &&
        typeof window.matchMedia === "function" &&
        window.matchMedia("(prefers-reduced-motion: reduce)").matches);
    const animation = prefersReduced ? "auto" : "smooth";
    const reveal = window.setTimeout(() => setSpotlightId(requestedSettingId), 0);
    const spotlightTimer = window.setTimeout(() => setSpotlightId(null), 2600);
    const timer = window.setTimeout(() => {
      const target = rootRef.current?.querySelector<HTMLElement>(
        `[data-setting-id="${requestedSettingId}"]`,
      );
      target?.scrollIntoView?.({ behavior: animation, block: "center" });
      if (target) {
        const controls = Array.from(
          target.querySelectorAll<HTMLElement>(
            "input:not([disabled]), select:not([disabled]), textarea:not([disabled]), button:not([disabled])",
          ),
        );
        const control =
          controls.find((item) => item.matches("input, select, textarea")) ?? controls[0];
        if (control) control.focus({ preventScroll: true });
        else {
          target.tabIndex = -1;
          target.focus({ preventScroll: true });
        }
      }
    }, 80);
    return () => {
      window.clearTimeout(timer);
      window.clearTimeout(reveal);
      window.clearTimeout(spotlightTimer);
    };
  }, [requestedPageId, requestedNonce, requestedSettingId]);

  const toggleSection = (sectionId: string) => {
    setCollapsed((current) => {
      const next = new Set(current);
      if (next.has(sectionId)) next.delete(sectionId);
      else next.add(sectionId);
      return next;
    });
  };

  const changeDetailLevel = (all: boolean) => {
    onShowAllSettingsChange(all);
    setCollapsed(initialCollapsed(page, focusRequest, all));
  };

  return (
    <div className="page settings-page" ref={rootRef} key={page.id}>
      <div className="page-heading">
        <div>
          <div className="eyebrow">LMB SETTINGS · {page.id.toUpperCase()}</div>
          <h1>{page.title}</h1>
          <p className="page-subtitle">{page.subtitle}</p>
        </div>
        <div className="page-heading__meta">
          <span className="meta-pill">{snapshot.baseline.presetName}</span>
          {page.id === "display" && (
            <span className={`meta-pill${snapshot.hdr.enabled ? " is-success" : ""}`}>
              HDR {snapshot.hdr.enabled ? "on" : "off"}
            </span>
          )}
        </div>
      </div>

      {page.sections.length > 1 && (
        <div className="detail-mode">
          <div className="detail-mode__copy">
            <span className="detail-mode__icon" aria-hidden="true">
              <SlidersHorizontal size={16} />
            </span>
            <p>
              <strong>{showAll ? "Every setting, in one view." : "Essentials first."}</strong>
              <span>
                {showAll
                  ? "All sections are expanded so you can compare and tune freely."
                  : "The main section is open, with specialist sections tucked below. Search still finds every setting."}
              </span>
            </p>
          </div>
          <div className="detail-mode__switch" role="group" aria-label="Settings detail level">
            <button
              type="button"
              aria-pressed={!showAll}
              className={!showAll ? "is-active" : ""}
              onClick={() => changeDetailLevel(false)}
            >
              Essentials
            </button>
            <button
              type="button"
              aria-pressed={showAll}
              className={showAll ? "is-active" : ""}
              onClick={() => changeDetailLevel(true)}
            >
              Show all
            </button>
          </div>
        </div>
      )}

      {page.id === "display" && hdrSettings.length === 2 && (
        <HdrStudio
          hdr={snapshot.hdr}
          settings={hdrSettings}
          peakSetting={peakSetting}
          displayPeak={displayPeak}
          detectingPeak={detectingPeak}
          peakError={peakError}
          disabled={disabled}
          selectedSettingId={selectedSettingId}
          spotlightSettingId={spotlightId}
          onInspect={onInspect}
          onChange={onChange}
          onReset={onResetHdrOverrides}
          onClearLegacyHud={onClearLegacyHudOverride}
          onRefreshPeak={onRefreshPeak}
        />
      )}
      {page.id === "display" && (
        <RtxHdrCard
          key={snapshot.install.root}
          bridge={bridge}
          root={snapshot.install.root}
          disabled={independentDisabled}
        />
      )}
      {page.id === "launch" && (
        <>
          <LaunchBehaviorCard
            autoClose={autoCloseOnLaunch}
            disabled={independentDisabled}
            onChange={onAutoCloseChange}
          />
          <DlcFixCard
            key={snapshot.install.root}
            bridge={bridge}
            root={snapshot.install.root}
            expectedRevision={snapshot.revision}
            disabled={disabled}
            readOnlyReason={snapshot.readOnlyReason}
            onApplied={onDlcFixApplied}
          />
        </>
      )}

      <div className="sections">
        {sections.map((section) => (
          <SectionView
            key={section.id}
            section={section}
            snapshot={snapshot}
            busy={busy}
            collapsed={collapsed.has(section.id)}
            onToggle={() => toggleSection(section.id)}
            selectedSettingId={selectedSettingId}
            spotlightSettingId={spotlightId}
            onInspect={onInspect}
            onChange={onChange}
            onRevertSettings={onRevertSettings}
          />
        ))}
      </div>
    </div>
  );
}

interface SectionViewProps {
  section: SettingSection;
  snapshot: SettingsSnapshot;
  busy: boolean;
  collapsed: boolean;
  onToggle: () => void;
  selectedSettingId: string | null;
  spotlightSettingId: string | null;
  onInspect: (setting: SettingView) => void;
  onChange: (setting: SettingView, value: JsonValue) => void;
  onRevertSettings: (settings: SettingView[], context: string) => void;
}

function SectionView({
  section,
  snapshot,
  busy,
  collapsed,
  onToggle,
  selectedSettingId,
  spotlightSettingId,
  onInspect,
  onChange,
  onRevertSettings,
}: SectionViewProps) {
  const modified = section.settings.filter((setting) => setting.modified);
  const disabled = busy || !snapshot.editable || snapshot.locked;
  const titleId = `section-${section.id}`;

  return (
    <section
      className={`setting-section${collapsed ? " is-collapsed" : ""}`}
      aria-labelledby={titleId}
    >
      <div className="section-head">
        <button
          type="button"
          className="section-toggle"
          aria-expanded={!collapsed}
          aria-controls={`${titleId}-body`}
          onClick={onToggle}
        >
          <ChevronDown size={16} aria-hidden="true" className="section-chevron" />
          <span className="section-title" id={titleId}>
            {section.title}
          </span>
          <span className="section-count">{section.settings.length}</span>
          {modified.length > 0 && (
            <span className="section-changed">{modified.length} changed</span>
          )}
        </button>
        {modified.length > 0 && (
          <button
            type="button"
            className="text-button section-reset"
            disabled={disabled}
            onClick={() => onRevertSettings(modified, section.title)}
          >
            <RotateCcw size={13} aria-hidden="true" />
            Reset section
          </button>
        )}
      </div>
      <div
        className={`section-body-reveal${collapsed ? " is-collapsed" : ""}`}
        aria-hidden={collapsed || undefined}
        inert={collapsed || undefined}
      >
        <div id={`${titleId}-body`} className="section-body">
          {section.description && <p className="section-description">{section.description}</p>}
          <div className="setting-list">
            {section.settings.map((setting) => (
              <SettingRow
                key={setting.id}
                setting={setting}
                disabled={disabled}
                selected={selectedSettingId === setting.id}
                spotlight={spotlightSettingId === setting.id}
                onInspect={() => onInspect(setting)}
                onChange={(value) => onChange(setting, value)}
              />
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}

interface SettingRowProps {
  setting: SettingView;
  disabled: boolean;
  selected: boolean;
  spotlight: boolean;
  onInspect: () => void;
  onChange: (value: JsonValue) => void;
}

function safeId(value: string): string {
  return value.replace(/[^a-zA-Z0-9_-]/g, "-");
}

function SettingRow({
  setting,
  disabled,
  selected,
  spotlight,
  onInspect,
  onChange,
}: SettingRowProps) {
  const labelId = `setting-label-${safeId(setting.id)}`;
  const descriptionId = `setting-desc-${safeId(setting.id)}`;
  const timing = whenLabel(setting);
  const status = describeStatus(setting);

  const warnTreeTessellation =
    setting.id === "graphics.tree_tessellation" && setting.value === true;

  return (
    <>
      <div
        className={`setting-row${selected ? " is-selected" : ""}${setting.modified ? " is-modified" : ""}${spotlight ? " is-spotlight" : ""}`}
        data-setting-id={setting.id}
        onMouseEnter={onInspect}
        onFocusCapture={onInspect}
      >
        <div className="setting-copy">
          <div className="setting-label-line">
            <span id={labelId} className="setting-label">
              {setting.label}
            </span>
            <span
              className={`modified-mark${setting.modified ? " is-shown" : ""}`}
              aria-hidden={!setting.modified}
            >
              changed
            </span>
            {timing &&
              (setting.when === "restart" || setting.when === "nextLaunch") &&
              setting.id !== "hdr.black-floor" && (
                <span className="timing-mark" title={timing}>
                  {timing}
                </span>
              )}
          </div>
          <p id={descriptionId} className="setting-description">
            {setting.description}
          </p>
          <div className={`setting-status-reveal${status ? " is-open" : ""}`} aria-hidden={!status}>
            <span className="setting-status">{status ?? "\u00a0"}</span>
          </div>
        </div>
        <div className="setting-action">
          <SettingControl
            key={setting.id}
            setting={setting}
            labelId={labelId}
            descriptionId={descriptionId}
            disabled={disabled}
            onChange={onChange}
          />
        </div>
      </div>
      {warnTreeTessellation && (
        <div className="setting-warning" role="note">
          <strong>Tree Tessellation is enabled</strong>
          <p>
            Tree Tessellation causes severe GPU overhead on foliage and is disabled by default in
            v0.7.0.
          </p>
          <button
            type="button"
            className="button button--quiet setting-warning__action"
            disabled={disabled}
            onClick={() => onChange(false)}
          >
            Disable Tree Tessellation
          </button>
        </div>
      )}
    </>
  );
}

function describeStatus(setting: SettingView): string | null {
  if (!setting.modified) return null;
  if (setting.kind === "select") {
    return `Baseline: ${displayValue(setting, setting.baseline)}`;
  }
  if (setting.kind === "boolean") {
    return `Baseline: ${displayValue(setting, setting.baseline)}`;
  }
  if (setting.kind === "integer" || setting.kind === "float") {
    return `Baseline: ${displayValue(setting, setting.baseline)}`;
  }
  return null;
}
