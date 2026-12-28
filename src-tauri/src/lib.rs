use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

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
mod dlc_fix;
mod launch;
pub mod rtx_hdr;
mod updater;

use display::HdrDisplayInfo;
use dlc_fix::DlcFixStatus;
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
    let destination = selected.into_path().map_err(|error| {
        CommandError::new(
            "saveProfileFailed",
            format!("Sobia could not use that save location: {error}"),
        )
    })?;
    let destination = guarded_export_destination(Path::new(&root), destination)?;
    write_export_atomically(&destination, export.contents.as_bytes())?;
    Ok(Some(destination.display().to_string()))
}

fn guarded_export_destination(root: &Path, selected: PathBuf) -> Result<PathBuf, CommandError> {
    let appended_extension = selected.extension().is_none();
    let mut destination = selected;
    if appended_extension {
        destination.set_extension("toml");
        if destination.exists() {
            return Err(CommandError::new(
                "saveProfileConflict",
                format!(
                    "{} already exists. Type the full .toml file name so the save dialog can confirm replacement.",
                    destination.display()
                ),
            ));
        }
    }
    let config = root.join("lmb.toml");
    let same_file = destination.exists()
        && config.exists()
        && match (
            std::fs::canonicalize(&destination),
            std::fs::canonicalize(&config),
        ) {
            (Ok(destination), Ok(config)) => destination == config,
            _ => false,
        };
    let same_name_in_config_folder = match (destination.parent(), config.parent()) {
        (Some(destination_parent), Some(config_parent)) => {
            match (
                std::fs::canonicalize(destination_parent),
                std::fs::canonicalize(config_parent),
            ) {
                (Ok(destination_parent), Ok(config_parent)) => {
                    destination_parent == config_parent
                        && destination
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.eq_ignore_ascii_case("lmb.toml"))
                }
                _ => false,
            }
        }
        _ => false,
    };
    if same_file || same_name_in_config_folder {
        return Err(CommandError::new(
            "saveProfileConflict",
            "Sobia never exports over the live lmb.toml settings file. Choose another file name.",
        ));
    }
    Ok(destination)
}

fn write_export_atomically(destination: &Path, contents: &[u8]) -> Result<(), CommandError> {
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = destination.file_name().ok_or_else(|| {
        CommandError::new(
            "saveProfileFailed",
            "Choose a file name for the profile export.",
        )
    })?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    for attempt in 0..8_u32 {
        let temp = parent.join(format!(
            ".{}.{}.{nonce}-{attempt}.tmp",
            name.to_string_lossy(),
            std::process::id()
        ));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(CommandError::new(
                    "saveProfileFailed",
                    format!(
                        "Sobia could not prepare the export in {}: {error}",
                        parent.display()
                    ),
                ));
            }
        };
        let written = (|| -> std::io::Result<()> {
            file.write_all(contents)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&temp, destination)
        })();
        if let Err(error) = written {
            let _ = std::fs::remove_file(&temp);
            return Err(CommandError::new(
                "saveProfileFailed",
                format!(
                    "Sobia could not save the profile at {}: {error}",
                    destination.display()
                ),
            ));
        }
        return Ok(());
    }
    Err(CommandError::new(
        "saveProfileFailed",
        "Sobia could not create a temporary export file. Try saving under another name.",
    ))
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
#[allow(clippy::needless_pass_by_value)]
fn close_while_playing(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
) -> Result<(), CommandError> {
    if manager.status().phase != "running" {
        return Err(CommandError::new(
            "notRunning",
            "Sobia will stay open because LMB is no longer reported as running.",
        ));
    }
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| CommandError::new("closeFailed", "Sobia could not find its main window."))?;
    window.close().map_err(|error| {
        CommandError::new(
            "closeFailed",
            format!("Sobia could not close itself: {error}"),
        )
    })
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

impl From<dlc_fix::DlcFixError> for CommandError {
    fn from(error: dlc_fix::DlcFixError) -> Self {
        Self::new(error.code, error.message)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DlcFixOutcome {
    snapshot: SettingsSnapshot,
    status: DlcFixStatus,
}

fn dlc_data_directory(app: &AppHandle) -> Result<PathBuf, CommandError> {
    app.path().app_local_data_dir().map_err(|error| {
        CommandError::new(
            "dlcFixDataDirectoryUnavailable",
            format!("Sobia could not locate its application data folder: {error}"),
        )
    })
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn dlc_fix_status(app: AppHandle, root: String) -> Result<DlcFixStatus, CommandError> {
    let data_dir = dlc_data_directory(&app)?;
    Ok(dlc_fix::status(&data_dir, Path::new(&root)))
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
async fn dlc_fix_download_and_enable(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    root: String,
    expected_revision: String,
) -> Result<DlcFixOutcome, CommandError> {
    ensure_not_launching(&manager)?;
    let install = Path::new(&root);
    let current = load_snapshot(install).map_err(CommandError::from)?;
    if !current.editable || current.locked {
        return Err(CommandError::new(
            "dlcFixNotWritable",
            "This LMB installation is read-only or currently running. Close LMB and reload before enabling the DLC fix.",
        ));
    }
    let data_dir = dlc_data_directory(&app)?;
    if let Some(existing) = sobia_lmb::runtime_dll_override(install)
        && !dlc_fix::override_matches_managed(&data_dir, &existing)
    {
        return Err(CommandError::new(
            "dlcFixForeignOverride",
            format!(
                "LARP_RUNTIME_DLL is already set to a different path ({existing}). Sobia will not replace another loader override."
            ),
        ));
    }
    dlc_fix::download_and_install(&data_dir).await?;
    // The download can take minutes. Re-check the live launch manager, current
    // configuration and revision after the await before writing anything.
    ensure_not_launching(&manager)?;
    let latest = load_snapshot(install).map_err(CommandError::from)?;
    if !latest.editable || latest.locked {
        return Err(CommandError::new(
            "dlcFixNotWritable",
            "LMB started or its settings changed during the download. Nothing was written; close LMB, reload, then enable the cached DLC fix.",
        ));
    }
    if latest.revision != expected_revision {
        return Err(CommandError::new(
            "staleRevision",
            "LMB settings changed during the download. Nothing was written; reload and enable the cached DLC fix.",
        ));
    }
    if let Some(existing) = sobia_lmb::runtime_dll_override(install)
        && !dlc_fix::override_matches_managed(&data_dir, &existing)
    {
        return Err(CommandError::new(
            "dlcFixForeignOverride",
            "LARP_RUNTIME_DLL changed during the download. Sobia left that other loader override untouched.",
        ));
    }
    let managed_path = dlc_fix::status(&data_dir, install).managed_dll_path;
    let snapshot = sobia_lmb::apply_runtime_dll_override(
        install,
        &expected_revision,
        Some(&managed_path),
        &backup_directory(&app)?,
    )
    .map_err(CommandError::from)?;
    let status = dlc_fix::status(&data_dir, install);
    Ok(DlcFixOutcome { snapshot, status })
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn dlc_fix_disable(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    root: String,
    expected_revision: String,
) -> Result<DlcFixOutcome, CommandError> {
    ensure_not_launching(&manager)?;
    let install = Path::new(&root);
    let data_dir = dlc_data_directory(&app)?;
    if let Some(existing) = sobia_lmb::runtime_dll_override(install)
        && !dlc_fix::override_matches_managed(&data_dir, &existing)
    {
        return Err(CommandError::new(
            "dlcFixForeignOverride",
            "LARP_RUNTIME_DLL was set by something else. Sobia left it untouched.",
        ));
    }
    let snapshot = sobia_lmb::apply_runtime_dll_override(
        install,
        &expected_revision,
        None,
        &backup_directory(&app)?,
    )
    .map_err(CommandError::from)?;
    let status = dlc_fix::status(&data_dir, install);
    Ok(DlcFixOutcome { snapshot, status })
}

impl From<updater::UpdateError> for CommandError {
    fn from(error: updater::UpdateError) -> Self {
        Self::new(error.code(), error.to_string())
    }
}

fn update_staging_directory(app: &AppHandle) -> Result<PathBuf, CommandError> {
    app.path()
        .app_local_data_dir()
        .map(|directory| directory.join("updates"))
        .map_err(|error| {
            CommandError::new(
                "updateStagingUnavailable",
                format!("Sobia could not locate its update staging folder: {error}"),
            )
        })
}

impl From<rtx_hdr::RtxHdrError> for CommandError {
    fn from(error: rtx_hdr::RtxHdrError) -> Self {
        let code = match error.code {
            rtx_hdr::RtxHdrErrorCode::InvalidExecutable => "rtxInvalidExecutable",
            rtx_hdr::RtxHdrErrorCode::NvapiUnavailable => "rtxNvapiUnavailable",
            rtx_hdr::RtxHdrErrorCode::NvapiCallFailed => "rtxNvapiCallFailed",
            rtx_hdr::RtxHdrErrorCode::ProfileNotFound => "rtxProfileNotFound",
            rtx_hdr::RtxHdrErrorCode::ProfileMismatch => "rtxProfileMismatch",
            rtx_hdr::RtxHdrErrorCode::UnsupportedSettingType => "rtxUnsupportedSettingType",
            rtx_hdr::RtxHdrErrorCode::ElevationRequired => "rtxElevationRequired",
            rtx_hdr::RtxHdrErrorCode::WriteFailed => "rtxWriteFailed",
            rtx_hdr::RtxHdrErrorCode::VerificationFailed => "rtxVerificationFailed",
            rtx_hdr::RtxHdrErrorCode::BackupNotFound => "rtxBackupNotFound",
            rtx_hdr::RtxHdrErrorCode::BackupInvalid => "rtxBackupInvalid",
            rtx_hdr::RtxHdrErrorCode::BackupWriteFailed => "rtxBackupWriteFailed",
            rtx_hdr::RtxHdrErrorCode::BackupRemoveFailed => "rtxBackupRemoveFailed",
            rtx_hdr::RtxHdrErrorCode::DataDirectoryUnavailable => "rtxDataDirectoryUnavailable",
        };
        Self::new(code, error.to_string())
    }
}

fn app_data_directory(app: &AppHandle) -> Result<PathBuf, CommandError> {
    app.path().app_local_data_dir().map_err(|error| {
        CommandError::new(
            "rtxDataDirectoryUnavailable",
            format!("Sobia could not locate its local application data folder: {error}"),
        )
    })
}

/// NVIDIA associates the running game with LMB's runtime executable, not the
/// storage-only `game_scarlett_master.exe` beside LMB. Sobia never accepts a
/// caller-supplied arbitrary path for a driver-profile operation.
fn game_executable_for(root: &str) -> Result<PathBuf, CommandError> {
    let install = Path::new(root);
    let executable = install.join("larp.exe");
    if executable.is_file() {
        Ok(executable)
    } else {
        Err(CommandError::new(
            "rtxGameExecutableNotFound",
            "Sobia could not find LMB's larp.exe runtime in the supported install folder.",
        ))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RtxHdrView {
    #[serde(flatten)]
    status: rtx_hdr::RtxHdrStatus,
    pending_backup: bool,
}

fn rtx_view(executable: &Path, data_dir: &Path) -> Result<RtxHdrView, CommandError> {
    let status = rtx_hdr::status(executable)?;
    let pending_backup = rtx_hdr::pending_backup(executable, data_dir)?.is_some();
    Ok(RtxHdrView {
        status,
        pending_backup,
    })
}

/// Windows PowerShell `-EncodedCommand` takes UTF-16LE bytes as base64. Passing
/// the script this way avoids a predictable, user-writable `.ps1` path that
/// another process could replace before the elevated process reads it.
fn powershell_encoded_command(script: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        encoded.push(char::from(ALPHABET[usize::from(a >> 2)]));
        encoded.push(char::from(
            ALPHABET[usize::from((a & 0x03) << 4 | (b >> 4))],
        ));
        encoded.push(if chunk.len() > 1 {
            char::from(ALPHABET[usize::from((b & 0x0f) << 2 | (c >> 6))])
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            char::from(ALPHABET[usize::from(c & 0x3f)])
        } else {
            '='
        });
    }
    encoded
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn rtx_hdr_status(app: AppHandle, root: String) -> Result<RtxHdrView, CommandError> {
    let executable = game_executable_for(&root)?;
    rtx_view(&executable, &app_data_directory(&app)?)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn rtx_hdr_disable(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    root: String,
) -> Result<RtxHdrView, CommandError> {
    ensure_not_launching(&manager)?;
    let executable = game_executable_for(&root)?;
    let data_dir = app_data_directory(&app)?;
    rtx_hdr::disable(&executable, &data_dir)?;
    rtx_view(&executable, &data_dir)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn rtx_hdr_restore(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    root: String,
) -> Result<RtxHdrView, CommandError> {
    ensure_not_launching(&manager)?;
    let executable = game_executable_for(&root)?;
    let data_dir = app_data_directory(&app)?;
    rtx_hdr::restore_from(&executable, &data_dir)?;
    rtx_view(&executable, &data_dir)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
async fn rtx_hdr_disable_elevated(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    root: String,
) -> Result<RtxHdrView, CommandError> {
    ensure_not_launching(&manager)?;
    let executable = game_executable_for(&root)?;
    let data_dir = app_data_directory(&app)?;
    let view = tauri::async_runtime::spawn_blocking(move || -> Result<RtxHdrView, CommandError> {
        let script = rtx_hdr::elevated_disable_script(&executable, &data_dir)?;
        let encoded = powershell_encoded_command(&script);
        let outer = format!(
            "$ErrorActionPreference='Stop'; $p=Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\\WindowsPowerShell\\v1.0\\powershell.exe') -ArgumentList @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-EncodedCommand','{encoded}') -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode"
        );
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            let powershell = PathBuf::from(system_root)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            let status = Command::new(&powershell)
                .args(["-NoProfile", "-NonInteractive", "-Command", &outer])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|error| {
                    CommandError::new(
                        "rtxElevationFailed",
                        format!("Sobia could not start the administrator helper: {error}"),
                    )
                })?;
            if !status.status.success() {
                return Err(CommandError::new(
                    "rtxElevationFailed",
                    "Administrator approval was declined or the elevated profile write did not succeed. Any original values remain backed up; no change is reported unless the fresh read matches.",
                ));
            }
        }
        #[cfg(not(windows))]
        {
            let _ = &outer;
            return Err(CommandError::new(
                "rtxNvapiUnavailable",
                "NVIDIA RTX HDR profile control is only available on Windows.",
            ));
        }
        #[allow(unreachable_code)]
        let view = rtx_view(&executable, &data_dir)?;
        if !view.status.available || view.status.enabled != Some(false) {
            return Err(CommandError::new(
                "rtxVerificationFailed",
                "The elevated helper exited successfully, but Sobia could not confirm that RTX HDR is off in this game's NVIDIA profile. Review the backup and profile status before trying again.",
            ));
        }
        Ok(view)
    })
    .await
    .map_err(|error| {
        CommandError::new(
            "rtxElevationFailed",
            format!("The administrator helper stopped unexpectedly: {error}"),
        )
    })??;
    Ok(view)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
async fn rtx_hdr_restore_elevated(
    app: AppHandle,
    manager: State<'_, LaunchManager>,
    root: String,
) -> Result<RtxHdrView, CommandError> {
    ensure_not_launching(&manager)?;
    let executable = game_executable_for(&root)?;
    let data_dir = app_data_directory(&app)?;
    let view = tauri::async_runtime::spawn_blocking(move || -> Result<RtxHdrView, CommandError> {
        let script = rtx_hdr::elevated_restore_script(&executable, &data_dir)?;
        let encoded = powershell_encoded_command(&script);
        let outer = format!(
            "$ErrorActionPreference='Stop'; $p=Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\\WindowsPowerShell\\v1.0\\powershell.exe') -ArgumentList @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-EncodedCommand','{encoded}') -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode"
        );
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            let powershell = PathBuf::from(system_root)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            let status = Command::new(&powershell)
                .args(["-NoProfile", "-NonInteractive", "-Command", &outer])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|error| {
                    CommandError::new(
                        "rtxElevationFailed",
                        format!("Sobia could not start the administrator helper: {error}"),
                    )
                })?;
            if !status.status.success() {
                return Err(CommandError::new(
                    "rtxElevationFailed",
                    "Administrator approval was declined or the elevated restore did not succeed. The original-values backup remains available.",
                ));
            }
        }
        #[cfg(not(windows))]
        {
            let _ = &outer;
            return Err(CommandError::new(
                "rtxNvapiUnavailable",
                "NVIDIA RTX HDR profile control is only available on Windows.",
            ));
        }
        #[allow(unreachable_code)]
        {
            // The elevated script only reports NVAPI call success. Require the
            // normal restore pass to read back the original own values and
            // consume the backup before Sobia reports success.
            rtx_hdr::restore_from(&executable, &data_dir)?;
            rtx_view(&executable, &data_dir)
        }
    })
    .await
    .map_err(|error| {
        CommandError::new(
            "rtxElevationFailed",
            format!("The administrator helper stopped unexpectedly: {error}"),
        )
    })??;
    Ok(view)
}

#[tauri::command]
async fn check_for_update() -> Result<updater::UpdateStatus, CommandError> {
    updater::check_latest().await.map_err(CommandError::from)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
async fn download_update(
    app: AppHandle,
    candidate: updater::UpdateCandidate,
) -> Result<updater::StagedUpdate, CommandError> {
    let staging = update_staging_directory(&app)?;
    updater::download_and_verify(&candidate, &staging)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn install_update(app: AppHandle, candidate: updater::UpdateCandidate) -> Result<(), CommandError> {
    let staging = update_staging_directory(&app)?;
    updater::launch_staged_installer(&candidate, &staging).map_err(CommandError::from)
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
            close_while_playing,
            launch_status,
            read_launch_log,
            detect_hdr_display,
            dlc_fix_status,
            dlc_fix_download_and_enable,
            dlc_fix_disable,
            rtx_hdr_status,
            rtx_hdr_disable,
            rtx_hdr_restore,
            rtx_hdr_disable_elevated,
            rtx_hdr_restore_elevated,
            check_for_update,
            download_update,
            install_update,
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
    use std::fs;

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

    #[test]
    fn profile_exports_never_overwrite_live_settings_and_replace_atomically() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("lmb.toml"), b"live = true\n").unwrap();
        let error = guarded_export_destination(root, root.join("lmb")).unwrap_err();
        assert_eq!(error.code, "saveProfileConflict");
        let error = guarded_export_destination(root, root.join("LMB.TOML")).unwrap_err();
        assert_eq!(error.code, "saveProfileConflict");
        assert_eq!(fs::read(root.join("lmb.toml")).unwrap(), b"live = true\n");

        let target = guarded_export_destination(root, root.join("my-tuning")).unwrap();
        assert_eq!(
            target.file_name(),
            Some(std::ffi::OsStr::new("my-tuning.toml"))
        );
        write_export_atomically(&target, b"name = 'First'\n").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"name = 'First'\n");
        let error = guarded_export_destination(root, root.join("my-tuning")).unwrap_err();
        assert_eq!(error.code, "saveProfileConflict");

        let existing = root.join("existing.toml");
        fs::write(&existing, b"old").unwrap();
        let confirmed = guarded_export_destination(root, existing.clone()).unwrap();
        write_export_atomically(&confirmed, b"name = 'Replacement'\n").unwrap();
        assert_eq!(fs::read(&existing).unwrap(), b"name = 'Replacement'\n");
        let leftovers: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name.to_string_lossy().ends_with(".tmp"))
            .collect();
        assert_eq!(leftovers.len(), 0);
    }
}
