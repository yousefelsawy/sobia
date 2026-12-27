import { GitCompareArrows, Palette, Search } from "lucide-react";

import type { SettingsPage, ViewId } from "../lib/types";

interface TopBarProps {
  pages: SettingsPage[];
  view: ViewId;
  changedCount: number;
  onNavigate: (view: ViewId) => void;
  onSearch: () => void;
}

export function TopBar({ pages, view, changedCount, onNavigate, onSearch }: TopBarProps) {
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
