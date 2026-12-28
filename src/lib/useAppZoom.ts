import { useEffect, useRef, useState } from "react";

import { isTauriRuntime } from "./bridge";

export const APP_ZOOM_LEVELS = [0.8, 0.9, 1, 1.1, 1.15, 1.25, 1.5, 1.75, 2] as const;
export const DEFAULT_APP_ZOOM = 1.15;
const ZOOM_STORAGE_KEY = "sobia.zoom.v1";

function normalizeZoom(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_APP_ZOOM;
  return APP_ZOOM_LEVELS.reduce((nearest, level) =>
    Math.abs(level - value) < Math.abs(nearest - value) ? level : nearest,
  );
}

function loadZoom(): number {
  try {
    const stored = Number.parseFloat(window.localStorage.getItem(ZOOM_STORAGE_KEY) ?? "");
    return Number.isFinite(stored) ? normalizeZoom(stored) : DEFAULT_APP_ZOOM;
  } catch {
    return DEFAULT_APP_ZOOM;
  }
}

type LayoutBand = "wide" | "compact" | "narrow" | "mobile" | "tiny";

function browserLayoutBand(zoom: number): LayoutBand {
  // CSS zoom in the browser demo does not update media-query widths.
  // Mirror the breakpoints on a data attribute for the CSS fallback.
  const effectiveWidth = window.innerWidth / zoom;
  if (effectiveWidth <= 620) return "tiny";
  if (effectiveWidth <= 900) return "mobile";
  if (effectiveWidth <= 1000) return "narrow";
  if (effectiveWidth <= 1310) return "compact";
  return "wide";
}

const FALLBACK_VARIABLES = [
  "--app-zoom",
  "--app-viewport-width",
  "--app-viewport-height",
  "--app-modal-max-height",
];

function applyCssZoomFallback(zoom: number) {
  const root = document.documentElement;
  const shell = document.querySelector<HTMLElement>(".app-shell");
  const width = window.innerWidth / zoom;
  const height = window.innerHeight / zoom;
  const band = browserLayoutBand(zoom);
  root.style.setProperty("--app-zoom", String(zoom));
  // Chromium's viewport units can lag across root zoom changes. Set explicit
  // CSS-pixel dimensions from the real window instead of dividing 100vw/vh,
  // and put them directly on the shell so zoomed custom properties cannot
  // leave its layout one frame behind.
  if (shell) {
    shell.style.width = `${width}px`;
    if (band === "mobile" || band === "tiny") {
      // Wrapped toolbars and flowing settings need normal document height;
      // the minimum keeps the footer at the bottom of short pages.
      shell.style.height = "auto";
      shell.style.minHeight = `${height}px`;
    } else {
      shell.style.height = `${height}px`;
      shell.style.removeProperty("min-height");
    }
    shell.style.zoom = String(zoom);
  }
  root.style.setProperty("--app-viewport-width", `${width}px`);
  root.style.setProperty("--app-viewport-height", `${height}px`);
  root.style.setProperty(
    "--app-modal-max-height",
    `${Math.round((window.innerHeight / zoom) * 0.76)}px`,
  );
  root.style.zoom = "";
  root.dataset.uiBand = band;
}

/** Persistent browser-like page zoom with Ctrl+wheel and keyboard shortcuts. */
export function useAppZoom() {
  const [zoom, setZoom] = useState(loadZoom);
  const lastWheelStep = useRef(0);

  useEffect(() => {
    try {
      window.localStorage.setItem(ZOOM_STORAGE_KEY, String(zoom));
    } catch {
      // Zoom still works for this session when storage is unavailable.
    }
    if (isTauriRuntime()) {
      const root = document.documentElement;
      for (const property of FALLBACK_VARIABLES) root.style.removeProperty(property);
      root.style.zoom = "";
      delete root.dataset.uiBand;
      const shell = document.querySelector<HTMLElement>(".app-shell");
      if (shell) {
        shell.style.removeProperty("width");
        shell.style.removeProperty("height");
        shell.style.removeProperty("min-height");
        shell.style.removeProperty("zoom");
      }
      let cancelled = false;
      let stopFallback: (() => void) | null = null;
      void import("@tauri-apps/api/webview")
        .then(({ getCurrentWebview }) => {
          if (!cancelled) return getCurrentWebview().setZoom(zoom);
        })
        .catch(() => {
          if (cancelled) return;
          const updateFallback = () => applyCssZoomFallback(zoom);
          updateFallback();
          window.addEventListener("resize", updateFallback);
          stopFallback = () => window.removeEventListener("resize", updateFallback);
        });
      return () => {
        cancelled = true;
        stopFallback?.();
      };
    }
    const updateFallback = () => applyCssZoomFallback(zoom);
    updateFallback();
    window.addEventListener("resize", updateFallback);
    return () => {
      window.removeEventListener("resize", updateFallback);
      const shell = document.querySelector<HTMLElement>(".app-shell");
      shell?.style.removeProperty("width");
      shell?.style.removeProperty("height");
      shell?.style.removeProperty("min-height");
      shell?.style.removeProperty("zoom");
      delete document.documentElement.dataset.uiBand;
    };
  }, [zoom]);

  useEffect(() => {
    const stepZoom = (direction: 1 | -1 | 0) => {
      setZoom((current) => {
        if (direction === 0) return DEFAULT_APP_ZOOM;
        const index = APP_ZOOM_LEVELS.indexOf(current as (typeof APP_ZOOM_LEVELS)[number]);
        const next = Math.min(
          APP_ZOOM_LEVELS.length - 1,
          Math.max(0, (index < 0 ? 3 : index) + direction),
        );
        return APP_ZOOM_LEVELS[next]!;
      });
    };
    const onWheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return;
      event.preventDefault();
      const now = Date.now();
      if (now - lastWheelStep.current < 120 || event.deltaY === 0) return;
      lastWheelStep.current = now;
      stepZoom(event.deltaY < 0 ? 1 : -1);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey) return;
      if (event.key === "+" || event.key === "=") {
        event.preventDefault();
        stepZoom(1);
      } else if (event.key === "-" || event.key === "_") {
        event.preventDefault();
        stepZoom(-1);
      } else if (event.key === "0") {
        event.preventDefault();
        stepZoom(0);
      }
    };
    window.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("wheel", onWheel);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, []);

  return {
    zoom,
    percent: Math.round(zoom * 100),
    canZoomIn: zoom < APP_ZOOM_LEVELS.at(-1)!,
    canZoomOut: zoom > APP_ZOOM_LEVELS[0]!,
    zoomIn: () =>
      setZoom((current) => {
        const index = APP_ZOOM_LEVELS.indexOf(current as (typeof APP_ZOOM_LEVELS)[number]);
        return APP_ZOOM_LEVELS[Math.min(APP_ZOOM_LEVELS.length - 1, Math.max(0, index) + 1)]!;
      }),
    zoomOut: () =>
      setZoom((current) => {
        const index = APP_ZOOM_LEVELS.indexOf(current as (typeof APP_ZOOM_LEVELS)[number]);
        return APP_ZOOM_LEVELS[Math.max(0, Math.max(0, index) - 1)]!;
      }),
    resetZoom: () => setZoom(DEFAULT_APP_ZOOM),
  };
}
