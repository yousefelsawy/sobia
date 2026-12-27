use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sobia_lmb::{
    MAX_PROFILE_BYTES, ProfileExport, ProfileImportPreview, SettingChange, SettingsSnapshot,
    SobiaError, apply_builtin_profile as apply_lmb_builtin_profile,
    apply_changes as apply_lmb_changes, apply_imported_profile as apply_lmb_imported_profile,
    export_profile as export_lmb_profile, load_snapshot, preview_imported_profile,
    reset_hdr_overrides as reset_lmb_hdr_overrides,
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BuiltinProfileRequest {
    root: String,
    expected_revision: String,
    profile_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportedProfileRequest {
    root: String,
    expected_revision: String,
    contents: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileFileSelection {
    name: String,
    setting_count: usize,
    stripped_keys: Vec<String>,
    contents: String,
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
fn apply_builtin_profile(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    request: BuiltinProfileRequest,
) -> Result<SettingsSnapshot, CommandError> {
    ensure_not_launching(&manager)?;
    let backups = backup_directory(&app)?;
    apply_lmb_builtin_profile(
        &PathBuf::from(&request.root),
        &request.expected_revision,
        &request.profile_id,
        &backups,
    )
    .map_err(CommandError::from)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri's command extractor owns its arguments.
fn apply_imported_profile(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    request: ImportedProfileRequest,
) -> Result<SettingsSnapshot, CommandError> {
    ensure_not_launching(&manager)?;
    let backups = backup_directory(&app)?;
    apply_lmb_imported_profile(
        &PathBuf::from(&request.root),
        &request.expected_revision,
        &request.contents,
        &backups,
    )
    .map_err(CommandError::from)
}

fn read_profile_selection(path: &Path) -> Result<ProfileFileSelection, CommandError> {
    let file = File::open(path).map_err(|error| {
        CommandError::new(
            "readProfileFailed",
            format!("Sobia could not open that profile file: {error}"),
        )
    })?;
    let metadata = file.metadata().map_err(|error| {
        CommandError::new(
            "readProfileFailed",
            format!("Sobia could not inspect that profile file: {error}"),
        )
    })?;
    if metadata.len() > MAX_PROFILE_BYTES as u64 {
        return Err(CommandError::new(
            "profileTooLarge",
            format!("Choose a profile file smaller than {MAX_PROFILE_BYTES} bytes."),
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_PROFILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            CommandError::new(
                "readProfileFailed",
                format!("Sobia could not read that profile file: {error}"),
            )
        })?;
    if bytes.len() > MAX_PROFILE_BYTES {
        return Err(CommandError::new(
            "profileTooLarge",
            format!("Choose a profile file smaller than {MAX_PROFILE_BYTES} bytes."),
        ));
    }
    let contents = String::from_utf8(bytes).map_err(|_| {
        CommandError::new(
            "invalidProfile",
            "This profile file is not UTF-8 text; export a fresh profile from LMB.",
        )
    })?;
    let preview: ProfileImportPreview =
        preview_imported_profile(&contents).map_err(CommandError::from)?;
    Ok(ProfileFileSelection {
        name: preview.name,
        setting_count: preview.setting_count,
        stripped_keys: preview.stripped_keys,
        contents,
    })
}

#[tauri::command]
async fn pick_profile_file(app: AppHandle) -> Result<Option<ProfileFileSelection>, CommandError> {
    let Some(selected) = app
        .dialog()
        .file()
        .set_title("Import an LMB or Sobia profile")
        .add_filter("LMB profile (TOML)", &["toml"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = selected.into_path().map_err(|error| {
        CommandError::new(
            "readProfileFailed",
            format!("Sobia could not use that profile file: {error}"),
        )
    })?;
    read_profile_selection(&path).map(Some)
}

#[tauri::command]
async fn save_profile_export(app: AppHandle, root: String) -> Result<Option<String>, CommandError> {
    let export: ProfileExport = export_lmb_profile(Path::new(&root)).map_err(CommandError::from)?;
    let Some(selected) = app
        .dialog()
        .file()
        .set_title("Export current LMB profile")
        .add_filter("LMB profile (TOML)", &["toml"])
        .set_file_name(&export.suggested_file_name)
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let mut destination = selected.into_path().map_err(|error| {
        CommandError::new(
            "saveProfileFailed",
            format!("Sobia could not use that save location: {error}"),
        )
    })?;
    if destination.extension().is_none() {
        destination.set_extension("toml");
    }
    std::fs::write(&destination, export.contents.as_bytes()).map_err(|error| {
        CommandError::new(
            "saveProfileFailed",
            format!("Sobia could not save the profile: {error}"),
        )
    })?;
    Ok(Some(destination.display().to_string()))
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
            detect_hdr_display,
            apply_builtin_profile,
            apply_imported_profile,
            pick_profile_file,
            save_profile_export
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
