use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sobia_lmb::{
    SettingChange, SettingsSnapshot, SobiaError, apply_changes as apply_lmb_changes, load_snapshot,
    reset_hdr_overrides as reset_lmb_hdr_overrides,
};
use tauri::{AppHandle, Manager, State};

mod display;
mod launch;

use display::HdrDisplayInfo;
use launch::{LaunchLogExcerpt, LaunchManager, LaunchStartError, LaunchStatus};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    description: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandError {
    code: String,
    message: String,
}

impl CommandError {
    fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl From<SobiaError> for CommandError {
    fn from(error: SobiaError) -> Self {
        Self::new(error.code(), error.to_string())
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplyRequest {
    root: String,
    expected_revision: String,
    changes: Vec<SettingChange>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetHdrRequest {
    root: String,
    expected_revision: String,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: "Sobia",
        version: env!("CARGO_PKG_VERSION"),
        description: "A calmer, themeable settings studio and launcher for Larp More Better.",
    }
}

#[tauri::command]
fn load_settings(root: String) -> Result<SettingsSnapshot, CommandError> {
    load_snapshot(&PathBuf::from(root)).map_err(CommandError::from)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri's command extractor requires an owned handle.
fn apply_settings(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    request: ApplyRequest,
) -> Result<SettingsSnapshot, CommandError> {
    ensure_not_launching(&manager)?;
    let backups = backup_directory(&app)?;
    apply_lmb_changes(
        &PathBuf::from(request.root),
        &request.expected_revision,
        &request.changes,
        &backups,
    )
    .map_err(CommandError::from)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri's command extractor requires an owned handle.
fn reset_hdr_overrides(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    request: ResetHdrRequest,
) -> Result<SettingsSnapshot, CommandError> {
    ensure_not_launching(&manager)?;
    let backups = backup_directory(&app)?;
    reset_lmb_hdr_overrides(
        &PathBuf::from(request.root),
        &request.expected_revision,
        &backups,
    )
    .map_err(CommandError::from)
}

fn ensure_not_launching(manager: &LaunchManager) -> Result<(), CommandError> {
    if manager.is_running() {
        Err(CommandError::new(
            "launchInProgress",
            "LMB is starting or running. Settings remain read-only until that launch ends.",
        ))
    } else {
        Ok(())
    }
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri's command extractor owns its arguments.
fn start_launch(
    root: String,
    manager: State<'_, LaunchManager>,
) -> Result<LaunchStatus, CommandError> {
    launch::start(&manager, &root).map_err(CommandError::from)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri's command extractor owns its arguments.
fn launch_status(manager: State<'_, LaunchManager>) -> LaunchStatus {
    manager.status()
}

#[tauri::command]
fn read_launch_log(root: String) -> Option<LaunchLogExcerpt> {
    launch::read_log(&PathBuf::from(root))
}

#[tauri::command]
fn detect_hdr_display() -> Result<HdrDisplayInfo, CommandError> {
    display::primary_hdr_peak()
        .map_err(|message| CommandError::new("displayDetectionFailed", message))
}

impl From<LaunchStartError> for CommandError {
    fn from(error: LaunchStartError) -> Self {
        match error {
            LaunchStartError::Plan(source) => source.into(),
            LaunchStartError::AlreadyRunning => {
                Self::new("launchInProgress", "An LMB launch is already in progress.")
            }
            LaunchStartError::Spawn(message) => Self::new("launchFailed", message),
        }
    }
}

fn backup_directory(app: &AppHandle) -> Result<PathBuf, CommandError> {
    app.path()
        .app_local_data_dir()
        .map(|directory| directory.join("backups"))
        .map_err(|error| {
            CommandError::new(
                "appDataUnavailable",
                format!("Sobia could not locate its application data folder: {error}"),
            )
        })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(LaunchManager::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            load_settings,
            apply_settings,
            reset_hdr_overrides,
            start_launch,
            launch_status,
            read_launch_log,
            detect_hdr_display
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sobia");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapter_errors_keep_a_stable_code_and_readable_message() {
        let error: CommandError = SobiaError::Locked.into();
        assert_eq!(error.code, "locked");
        assert!(error.message.contains("Another LMB launch"));
    }

    #[test]
    fn app_identity_matches_the_package() {
        let info = app_info();
        assert_eq!(info.name, "Sobia");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn settings_writes_are_blocked_while_a_managed_launch_is_running() {
        let manager = LaunchManager::default();
        assert!(ensure_not_launching(&manager).is_ok());
        manager.begin("C:\\fixture").unwrap();
        let error = ensure_not_launching(&manager).unwrap_err();
        assert_eq!(error.code, "launchInProgress");
    }
}
