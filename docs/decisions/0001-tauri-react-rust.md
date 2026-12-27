# ADR 0001: Tauri 2 with React, TypeScript, and Rust

- Status: accepted
- Date: 2026-12-27

## Context

Sobia needs a polished native desktop window, smooth UI, local theming, and
direct access to LMB's files and process model. The previous launcher the user
liked was a web-technology design with a native shell; a browser tab would
weaken local integration, while a fully custom native renderer would slow UI
iteration.

## Decision

Use Tauri 2 as the desktop shell, React + TypeScript (Vite) for presentation,
and Rust for the boundary and LMB adapter. Expose only explicit typed Tauri
commands. Do not add a generic shell plugin or remote web content.

## Consequences

- Small native shell and a familiar UI workflow.
- WebView2 is a runtime requirement on Windows; the build machine and target
  machine already have it.
- The webview is not trusted for filesystem or process authority. All sensitive
  operations live in Rust and are tested independently.
- CPU/GPU behavior of the webview still needs real-display validation,
  especially on a VRR monitor.
- A synthetic demo bridge lets the same React application run in a normal
  browser for fast visual review and Playwright screenshots without weakening
  the native boundary.
