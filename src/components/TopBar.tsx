import { GitCompareArrows, Minus, Palette, Plus, RefreshCw, Search } from "lucide-react";

import type { SettingsPage, ViewId } from "../lib/types";

interface TopBarProps {
  pages: SettingsPage[];
  view: ViewId;
  changedCount: number;
  zoomPercent: number;
  canZoomIn: boolean;
  canZoomOut: boolean;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onZoomReset: () => void;
  onNavigate: (view: ViewId) => void;
  onSearch: () => void;
  onUpdates: () => void;
}

export function TopBar({
  pages,
  view,
  changedCount,
  zoomPercent,
  canZoomIn,
  canZoomOut,
  onZoomIn,
  onZoomOut,
  onZoomReset,
  onNavigate,
  onSearch,
  onUpdates,
}: TopBarProps) {
  return (
    <header className="topbar">
      <button
        type="button"
        className="brand"
        onClick={() => onNavigate("overview")}
        aria-label="Sobia — open overview"
      >
        <img src="/sobia-mark.svg" alt="" className="brand__mark" width="38" height="38" />
        <span className="brand__copy">
          <span className="brand__name">Sobia</span>
          <span className="brand__tag">LMB studio</span>
        </span>
      </button>

      <nav className="primary-nav" aria-label="LMB settings">
        <button
          type="button"
          className={`nav-tab${view === "profiles" ? " is-active" : ""}`}
          aria-current={view === "profiles" ? "page" : undefined}
          onClick={() => onNavigate("profiles")}
        >
          Profiles
        </button>
        {pages.map((page) => (
          <button
            key={page.id}
            type="button"
            className={`nav-tab${view === page.id ? " is-active" : ""}`}
            aria-current={view === page.id ? "page" : undefined}
            onClick={() => onNavigate(page.id as ViewId)}
          >
            {page.id === "display"
              ? "Display & HDR"
              : page.id === "hud"
                ? "HUD & overlay"
                : page.title}
          </button>
        ))}
      </nav>

      <div className="topbar__actions">
        <div className="zoom-control" role="group" aria-label="Interface zoom">
          <button
            type="button"
            className="zoom-control__button"
            onClick={onZoomOut}
            disabled={!canZoomOut}
            aria-label="Zoom out"
            title="Zoom out — Ctrl + mouse wheel down or Ctrl + −"
          >
            <Minus size={14} aria-hidden="true" />
          </button>
          <button
            type="button"
            className="zoom-control__value"
            onClick={onZoomReset}
            aria-label={`Zoom ${zoomPercent} percent. Reset zoom`}
            title="Reset zoom — Ctrl + 0"
          >
            {zoomPercent}%
          </button>
          <button
            type="button"
            className="zoom-control__button"
            onClick={onZoomIn}
            disabled={!canZoomIn}
            aria-label="Zoom in"
            title="Zoom in — Ctrl + mouse wheel up or Ctrl + +"
          >
            <Plus size={14} aria-hidden="true" />
          </button>
        </div>
        <button
          type="button"
          className="search-trigger"
          aria-label="Search settings"
          onClick={onSearch}
        >
          <Search size={15} aria-hidden="true" />
          <span>Search</span>
          <kbd>Ctrl K</kbd>
        </button>
        <button
          type="button"
          className={`changed-trigger${view === "changed" ? " is-active" : ""}`}
          aria-label={`${changedCount} changed settings`}
          aria-current={view === "changed" ? "page" : undefined}
          onClick={() => onNavigate("changed")}
        >
          <GitCompareArrows size={15} aria-hidden="true" />
          <span>Changed</span>
          <span className="changed-count">{changedCount}</span>
        </button>
        <button
          type="button"
          className="icon-button"
          onClick={onUpdates}
          aria-label="Sobia updates"
          title="Check for Sobia updates"
        >
          <RefreshCw size={17} aria-hidden="true" />
        </button>
        <button
          type="button"
          className={`icon-button${view === "appearance" ? " is-active" : ""}`}
          onClick={() => onNavigate("appearance")}
          aria-label="Appearance and colors"
          aria-current={view === "appearance" ? "page" : undefined}
          title="Appearance and colors"
        >
          <Palette size={18} aria-hidden="true" />
        </button>
      </div>
    </header>
  );
}
