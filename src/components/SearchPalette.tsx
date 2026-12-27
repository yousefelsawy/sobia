import { CornerDownLeft, Search, X } from "lucide-react";
import { useMemo, useRef, useState, type KeyboardEvent } from "react";

import { settingSearchText } from "../lib/format";
import type { SettingsSnapshot, SettingView } from "../lib/types";
import { useModalFocusTrap } from "../lib/useModalFocusTrap";

interface SearchPaletteProps {
  snapshot: SettingsSnapshot;
  onClose: () => void;
  onSelect: (setting: SettingView, pageId: string) => void;
}

interface Result {
  setting: SettingView;
  pageId: string;
  pageTitle: string;
  sectionTitle: string;
}

export function SearchPalette({ snapshot, onClose, onSelect }: SearchPaletteProps) {
  const dialogRef = useRef<HTMLDivElement>(null);
  useModalFocusTrap(dialogRef, onClose);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const all = useMemo<Result[]>(
    () =>
      snapshot.pages.flatMap((page) =>
        page.sections.flatMap((section) =>
          section.settings.map((setting) => ({
            setting,
            pageId: page.id,
            pageTitle: page.title,
            sectionTitle: section.title,
          })),
        ),
      ),
    [snapshot.pages],
  );

  const results = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return all.slice(0, 9);
    const words = needle.split(/\s+/).filter(Boolean);
    return all
      .filter(({ setting }) => {
        const haystack = settingSearchText(setting);
        return words.every((word) => haystack.includes(word));
      })
      .sort((left, right) => {
        const leftStarts = left.setting.label.toLowerCase().startsWith(needle) ? 0 : 1;
        const rightStarts = right.setting.label.toLowerCase().startsWith(needle) ? 0 : 1;
        return leftStarts - rightStarts || left.setting.label.localeCompare(right.setting.label);
      })
      .slice(0, 12);
  }, [all, query]);

  const active = results.length === 0 ? -1 : Math.min(activeIndex, results.length - 1);

  const choose = (result: Result | undefined) => {
    if (result) onSelect(result.setting, result.pageId);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActiveIndex((index) => (results.length === 0 ? 0 : (index + 1) % results.length));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActiveIndex((index) =>
        results.length === 0 ? 0 : (index - 1 + results.length) % results.length,
      );
    } else if (event.key === "Enter") {
      event.preventDefault();
      choose(results[active]);
    }
  };

  return (
    <div
      className="search-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={dialogRef}
        className="search-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Search settings"
        tabIndex={-1}
        onKeyDown={handleKeyDown}
      >
        <div className="search-input-row">
          <Search size={18} aria-hidden="true" />
          <input
            data-autofocus="true"
            type="search"
            className="search-input"
            value={query}
            onChange={(event) => {
              setQuery(event.currentTarget.value);
              setActiveIndex(0);
            }}
            placeholder="Search labels, explanations, and setting keys…"
            aria-label="Search settings"
            aria-controls="search-results"
            aria-activedescendant={active >= 0 ? `search-result-${active}` : undefined}
          />
          <button
            type="button"
            className="search-close"
            onClick={onClose}
            aria-label="Close search"
          >
            <X size={16} aria-hidden="true" />
          </button>
        </div>
        <div
          className="search-results"
          id="search-results"
          role="listbox"
          aria-label="Search results"
        >
          {results.length === 0 && (
            <div className="search-empty">
              <span>No settings match “{query}”.</span>
              <small>Try a broader word such as HDR, shadows, or controller.</small>
            </div>
          )}
          {results.map((result, index) => (
            <button
              key={`${result.pageId}:${result.setting.id}`}
              id={`search-result-${index}`}
              type="button"
              role="option"
              aria-selected={index === active}
              className={`search-result${index === active ? " is-active" : ""}`}
              onMouseEnter={() => setActiveIndex(index)}
              onClick={() => choose(result)}
            >
              <span className="search-result__copy">
                <span className="search-result__label">{result.setting.label}</span>
                <span className="search-result__path">
                  {result.pageTitle} <span aria-hidden="true">/</span> {result.sectionTitle}
                </span>
              </span>
              {result.setting.modified && <span className="search-changed">changed</span>}
              {index === active && <CornerDownLeft size={14} aria-hidden="true" />}
            </button>
          ))}
        </div>
        <div className="search-footer">
          <span>
            <kbd>↑</kbd> <kbd>↓</kbd> move
          </span>
          <span>
            <kbd>Enter</kbd> open setting
          </span>
          <span>
            <kbd>Esc</kbd> close
          </span>
        </div>
      </div>
    </div>
  );
}
