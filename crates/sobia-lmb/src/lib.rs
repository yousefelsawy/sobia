//! Sobia's pure-Rust adapter for Larp More Better installations.
//!
//! This crate deliberately knows nothing about Tauri or the UI. It discovers the
//! supported installation contract, builds settings view models, validates
//! edits, and owns the lock/backup/atomic-write policy used by the desktop
//! boundary.

mod catalog;
mod discover;
mod document;
mod error;
mod model;
mod store;

pub use discover::{SUPPORTED_LMB_VERSION, inspect_install, launch_plan};
pub use error::SobiaError;
pub use model::{
    ApplyWhen, BaselineInfo, HdrSummary, InstallInfo, LaunchPlan, NoticeView, SettingChange,
    SettingKind, SettingOption, SettingSection, SettingView, SettingsPage, SettingsSnapshot,
};
pub use store::{
    LOCK_FILE, MAX_CONFIG_BYTES, apply_changes, describe_baseline, load_snapshot,
    reset_hdr_overrides,
};
