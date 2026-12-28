import {
  ArrowRight,
  ArrowUpRight,
  FolderOpen,
  Gamepad2,
  Monitor,
  PanelsTopLeft,
  Rocket,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Terminal,
} from "lucide-react";
import { shortPath } from "../lib/format";
import type { SettingsSnapshot, ViewId } from "../lib/types";

interface OverviewPageProps {
  snapshot: SettingsSnapshot;
  busy: boolean;
  onNavigate: (view: ViewId) => void;
  onChangeFolder: () => void;
}

const QUICK_LABELS: Record<string, string> = {
  graphics: "Upscaling, lighting, and detail",
  display: "Screen pacing and HDR scene targets",
  controls: "Input, first person, and DualSense",
  hud: "In-game HUD and F10 panel",
  launch: "Memory, shaders, and startup",
  advanced: "Experimental and raw engine values",
};

const PAGE_ICONS: Record<string, typeof SlidersHorizontal> = {
  graphics: SlidersHorizontal,
  display: Monitor,
  controls: Gamepad2,
  hud: PanelsTopLeft,
  launch: Rocket,
  advanced: Terminal,
};

export function OverviewPage({ snapshot, busy, onNavigate, onChangeFolder }: OverviewPageProps) {
  const version = snapshot.install.version ?? "unknown";
  const statusLabel = snapshot.editable ? "Verified contract" : "Read-only";
  const hdr = snapshot.hdr;

  return (
    <div className="page overview-page">
      <section className="overview-hero">
        <div className="overview-hero__copy">
          <div className="eyebrow">YOUR LMB, AT A GLANCE</div>
          <h1>
            Tune the picture.
            <br />
            <span>Keep the calm.</span>
          </h1>
          <p>
            A clear view of what LMB is doing, what you changed, and what stays at its default.
            Everything is local, reversible, and saved to the settings file LMB already uses.
          </p>
          <div className="overview-hero__actions">
            <button
              type="button"
              className="button button--primary"
              onClick={() => onNavigate("display")}
            >
              <Monitor size={16} aria-hidden="true" />
              Tune display &amp; HDR
              <ArrowRight size={15} aria-hidden="true" />
            </button>
            <button
              type="button"
              className="button button--quiet"
              onClick={onChangeFolder}
              disabled={busy}
            >
              <FolderOpen size={15} aria-hidden="true" />
              Change LMB folder
            </button>
          </div>
        </div>
        <div className="overview-hero__art" aria-hidden="true">
          <div className="hero-orbit hero-orbit--outer" />
          <div className="hero-orbit hero-orbit--inner" />
          <img src="/sobia-mark.svg" alt="" />
          <span className="hero-satellite hero-satellite--one" />
          <span className="hero-satellite hero-satellite--two" />
        </div>
      </section>

      <div className="overview-cards">
        <article className="summary-card summary-card--install">
          <div className="summary-card__top">
            <span className="summary-card__icon">
              <ShieldCheck size={17} aria-hidden="true" />
            </span>
            <span className="summary-card__label">INSTALL</span>
          </div>
          <div className="install-line">
            <strong>LMB {version}</strong>
            <span className={`status-pill${snapshot.editable ? " is-good" : ""}`}>
              {statusLabel}
            </span>
          </div>
          <p className="install-path" title={snapshot.install.root}>
            {shortPath(snapshot.install.root)}
          </p>
          <p className="summary-card__note">
            {snapshot.editable
              ? "Settings are writable. Comments, unknown keys, and raw values are preserved."
              : (snapshot.readOnlyReason ?? "Settings are open read-only.")}
          </p>
        </article>

        <article className="summary-card summary-card--hdr">
          <div className="summary-card__top">
            <span className="summary-card__icon">
              <Sparkles size={17} aria-hidden="true" />
            </span>
            <span className="summary-card__label">HDR SCENE</span>
            <span className={`status-pill${hdr.overridesActive ? " is-good" : ""}`}>
              {hdr.overridesActive ? "Pinned" : "Fallback"}
            </span>
          </div>
          <div className="hdr-glance" aria-label="HDR luminance summary">
            <div>
              <strong>{hdr.scenePaperWhite}</strong>
              <span>Scene · nits</span>
            </div>
            <div>
              <strong>{hdr.peakNits > 0 ? hdr.peakNits : "Auto"}</strong>
              <span>Peak · nits</span>
            </div>
            <div>
              <strong>{hdr.blackFloor.toFixed(3)}</strong>
              <span>Black floor</span>
            </div>
          </div>
          <p className="summary-card__note">
            Scene paper white and near-black cleanup are explicit optional startup targets.
          </p>
          <button type="button" className="summary-link" onClick={() => onNavigate("display")}>
            Open HDR controls
            <ArrowUpRight size={14} aria-hidden="true" />
          </button>
        </article>

        <article className="summary-card summary-card--changed">
          <div className="summary-card__top">
            <span className="summary-card__icon summary-card__icon--accent">
              <Sparkles size={17} aria-hidden="true" />
            </span>
            <span className="summary-card__label">FROM BASELINE</span>
            <span className="big-count">{snapshot.changedCount}</span>
          </div>
          <p className="baseline-name">{snapshot.baseline.presetName}</p>
          <p className="summary-card__note">{snapshot.baseline.summary}</p>
          <button type="button" className="summary-link" onClick={() => onNavigate("changed")}>
            {snapshot.changedCount > 0 ? "Review what changed" : "See changed settings"}
            <ArrowUpRight size={14} aria-hidden="true" />
          </button>
        </article>
      </div>

      <section className="quick-section" aria-labelledby="quick-title">
        <div className="quick-section__head">
          <div>
            <span className="quick-section__kicker">EXPLORE</span>
            <h2 id="quick-title">Jump back in</h2>
          </div>
          <span className="quick-section__hint">Each tab explains itself as you go.</span>
        </div>
        <div className="quick-grid">
          {snapshot.pages.map((page) => {
            const Icon = PAGE_ICONS[page.id] ?? SlidersHorizontal;
            const changed = page.sections
              .flatMap((section) => section.settings)
              .filter((setting) => setting.modified).length;
            return (
              <button
                key={page.id}
                type="button"
                className="quick-card"
                onClick={() => onNavigate(page.id as ViewId)}
              >
                <span className="quick-card__icon">
                  <Icon size={18} aria-hidden="true" />
                </span>
                <span className="quick-card__body">
                  <span className="quick-card__title">{page.title}</span>
                  <span className="quick-card__desc">{QUICK_LABELS[page.id] ?? page.subtitle}</span>
                </span>
                <span className="quick-card__aside">
                  {changed > 0 && <span className="quick-changed">{changed}</span>}
                  <ArrowUpRight size={15} aria-hidden="true" />
                </span>
              </button>
            );
          })}
        </div>
      </section>
    </div>
  );
}
