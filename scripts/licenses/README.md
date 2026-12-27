# Supplemental license texts

Some crates.io archives resolve for Sobia's Windows build without including a
license file. The generator uses these upstream texts for those packages; all
other texts are read from installed package sources.

- `alloc-stdlib-LICENSE` — from
  <https://github.com/dropbox/rust-alloc-no-stdlib/blob/master/LICENSE>
  (BSD-3-Clause; `alloc-stdlib` 0.3.0). Fetched 2026-12-27.
- `webview2-com-LICENSE` — from
  <https://github.com/wravery/webview2-rs/blob/master/LICENSE> (MIT; applies
  to `webview2-com`, `webview2-com-macros`, and `webview2-com-sys` 0.39.1 /
  0.8.1). Fetched 2026-12-27.

`selectors` (MPL-2.0) reuses the MPL-2.0 text already included by `cssparser`,
and `tauri-plugin` (Apache-2.0 OR MIT) reuses the license texts included by
`tauri` from the same project.
