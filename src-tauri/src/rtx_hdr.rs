#![cfg(windows)]
//! Explicit, consent-gated NVIDIA RTX HDR driver-override control.
//!
//! The module reads and edits only the RTX HDR settings owned by the NVIDIA
//! driver profile matched to one game executable. It exists because a
//! per-game RTX HDR driver override can conflict with HDR mods or in-game HDR.
//!
//! # What is touched
//!
//! Two DWORD settings in the game's own profile are inspected:
//!
//! * `RTX_HDR_ENABLE` (`0x00DD48FB`): `0` = off, `1` = on.
//! * RTX HDR "Driver Flags" / debanding (`0x00432F84`): `0` / absent = off,
//!   any non-zero value (for example `0x06`, `0x0A`, `0x02`) makes the driver
//!   apply RTX HDR itself. The reference RHI implementation calls this
//!   setting `RTX_HDR_DEBANDING`.
//!
//! The game's own values are read alongside the **effective** values, which
//! include settings inherited from the base/global profile (for example the
//! global RTX HDR toggle on `Base Profile`). [`disable`] then writes `0` to
//! whichever setting is effectively non-zero, after first saving the original
//! own values to a JSON backup. If the active value was inherited, this adds
//! an explicit own `0` override in the game's profile. [`restore`] writes the
//! original own DWORDs back (or deletes a setting that was originally absent,
//! returning the game to the inherited global state) and removes the backup.
//! The base/global profile itself is never modified.
//!
//! # Consent and elevation
//!
//! Nothing in this module runs automatically: [`status`] only reads, and
//! writes happen only when the caller explicitly invokes [`disable`],
//! [`restore`] or [`restore_from`]. The caller must show its own consent UI
//! before calling a writing function. This module never spawns an elevated
//! helper and never shows a UAC prompt; [`elevated_disable_script`] and
//! [`elevated_restore_script`] only return script text for a caller that has
//! already obtained consent.
//!
//! Writing or deleting `0x00432F84` is reported by the reference RHI code as needing
//! administrator rights. When a driver write fails, the returned
//! [`RtxHdrError`] uses [`RtxHdrErrorCode::ElevationRequired`] (and
//! `elevation_required == true`) when Windows/NVAPI denies the change or when
//! the driver-flags setting was involved. The caller should surface that
//! message and let the user decide whether to restart Sobia as administrator.
//!
//! # Backup location
//!
//! State is stored in `<data_dir>/rtx-hdr/<sanitized-stem>-<fnv64>.json`.
//! Call [`disable`] and [`restore_from`] with the same app-local data
//! directory (normally Tauri's `app_local_data_dir()`). [`restore`] is a
//! convenience for callers that do not have a Tauri handle: it uses
//! [`default_data_dir`] and also checks a legacy `<data_dir>/backups` location.
//!
//! # Safety notes
//!
//! * No real NVAPI call is made by the unit tests. They exercise buffer
//!   encode/decode, backup persistence and a simulated backend.
//! * `nvapi64.dll` is loaded dynamically from the absolute Windows System32
//!   directory with `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)` and
//!   only for the duration of one call. It is never linked at build time, and
//!   neither the application directory nor the current working directory is
//!   searched for it.
//! * A disabled setting becomes an explicit `0` in the game's profile. Restore
//!   writes the exact original DWORD back, or deletes the setting when it was
//!   absent before. Both paths are verified by reading the profile again from
//!   a fresh DRS session.
//! * If the game or driver rewrites its profile after a backup was taken, the
//!   backup restores the values seen at disable time. That is the documented
//!   meaning of "restore".
//! * Global/base profile RTX HDR values and other settings are never modified.
//!   They are read to compute the effective state and reported as effective
//!   fields by [`status`]; only the game's own profile is written.

use std::ffi::c_void;
use std::fs;
use std::io::{self, Write as _};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Public constants
// ---------------------------------------------------------------------------

/// NVAPI DRS setting id for RTX HDR enable (`0x00DD48FB`), as used by RHI.
pub const RTX_HDR_ENABLE_SETTING_ID: u32 = 0x00DD_48FB;

/// NVAPI DRS setting id for RTX HDR driver flags / debanding (`0x00432F84`),
/// as used by RHI. Writing or deleting this id requires administrator rights.
pub const RTX_HDR_DRIVER_FLAGS_SETTING_ID: u32 = 0x0043_2F84;

/// Value RHI writes when enabling RTX HDR "via driver" with no debanding.
pub const RTX_HDR_DRIVER_FLAGS_ENABLED_DEFAULT: u32 = 0x06;

/// Name of the folder created inside the supplied data directory.
const RTX_HDR_STATE_SUBDIR: &str = "rtx-hdr";

/// Version of the on-disk backup schema written by this module.
pub const RTX_HDR_BACKUP_SCHEMA_VERSION: u32 = 1;

/// Bundle identifier used by Tauri's app-local data directory for Sobia.
/// Keep this in sync with `tauri.conf.json`; [`restore_from`] does not depend
/// on it because it takes the directory explicitly.
const SOBIA_APP_IDENTIFIER: &str = "io.github.yousefelsawy.sobia";

// ---------------------------------------------------------------------------
// Public data types
// ---------------------------------------------------------------------------

/// Stable error code for UI presentation. Serialized in camelCase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RtxHdrErrorCode {
    /// The supplied executable path is missing or unusable.
    InvalidExecutable,
    /// `nvapi64.dll` or one of the required DRS entry points is unavailable.
    NvapiUnavailable,
    /// An NVAPI call returned a non-zero status (see `nvapi_status`).
    NvapiCallFailed,
    /// No NVIDIA driver profile matched the executable.
    ProfileNotFound,
    /// The profile that currently owns the executable differs from the backup.
    ProfileMismatch,
    /// A setting exists with a non-DWORD type or unexpected id.
    UnsupportedSettingType,
    /// The write needs an elevated (administrator) process.
    ElevationRequired,
    /// A non-privilege driver write failed.
    WriteFailed,
    /// The driver accepted the call but the read-back did not match the target.
    VerificationFailed,
    /// No backup exists for this executable.
    BackupNotFound,
    /// A backup exists but is corrupt, foreign, or has an unsupported schema.
    BackupInvalid,
    /// The backup file could not be persisted before a driver write.
    BackupWriteFailed,
    /// The driver was restored, but the consumed backup file could not be removed.
    BackupRemoveFailed,
    /// Sobia's local app-data directory could not be determined.
    DataDirectoryUnavailable,
}

/// A structured, serializable error. `elevation_required` is set only when the
/// caller should tell the user that an administrator process is needed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RtxHdrError {
    /// Stable machine-readable error code.
    pub code: RtxHdrErrorCode,
    /// English explanation safe to show to the user.
    pub message: String,
    /// Whether retrying from an elevated Sobia process is the expected remedy.
    pub elevation_required: bool,
    /// Raw NVAPI status when the error came from an NVAPI call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nvapi_status: Option<i32>,
}

impl RtxHdrError {
    fn new(code: RtxHdrErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            elevation_required: code == RtxHdrErrorCode::ElevationRequired,
            nvapi_status: None,
        }
    }

    fn with_status(mut self, status: i32) -> Self {
        self.nvapi_status = Some(status);
        self
    }
}

impl std::fmt::Display for RtxHdrError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for RtxHdrError {}

/// Result of reading the game's RTX HDR profile values.
///
/// `available` is true only when NVAPI works and a driver profile was matched.
/// `enabled` reflects the **effective** driver state: `Some(true)` when either
/// the own or inherited `RTX_HDR_ENABLE` / driver flags is non-zero.
///
/// `rtx_hdr_enable` / `driver_flags` are the profile's OWN values; a missing
/// field means the profile does not own that setting. `effective_rtx_hdr_enable`
/// / `effective_driver_flags` include values inherited from the base/global
/// profile (for example NVIDIA App's global RTX HDR toggle on `Base Profile`).
/// A setting that is effective but has no own counterpart is inherited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RtxHdrStatus {
    /// NVAPI was usable and a per-game NVIDIA profile was found.
    pub available: bool,
    /// Whether RTX HDR appears active for this game, including inherited values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Human-readable explanation, including why the status is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Name of the matched NVIDIA driver profile, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_name: Option<String>,
    /// Current own value of `RTX_HDR_ENABLE`, or absent if the profile does not set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtx_hdr_enable: Option<u32>,
    /// Current own value of RTX HDR driver flags, or absent if the profile does not set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver_flags: Option<u32>,
    /// Effective `RTX_HDR_ENABLE` (own value, otherwise inherited from the base profile).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_rtx_hdr_enable: Option<u32>,
    /// Effective RTX HDR driver flags (own value, otherwise inherited from the base profile).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_driver_flags: Option<u32>,
}

/// Which explicit write produced an [`RtxHdrResult`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RtxHdrAction {
    /// RTX HDR was switched off in the game's driver profile.
    Disable,
    /// The saved original profile values were put back.
    Restore,
}

/// Outcome of a successful [`disable`] or restore call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RtxHdrResult {
    /// The explicit action that was requested.
    pub action: RtxHdrAction,
    /// Whether any driver setting was actually written.
    pub changed: bool,
    /// The NVIDIA driver profile that was targeted.
    pub profile_name: String,
    /// The state file written by a disable, or consumed by a restore.
    pub backup_file: Option<String>,
    /// English summary safe to show to the user.
    pub detail: String,
}

/// The exported backup state. Also returned by [`pending_backup`] so a UI can
/// explain what restore would put back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RtxHdrBackup {
    /// Schema version; currently [`RTX_HDR_BACKUP_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Absolute executable path this backup belongs to.
    pub executable_path: String,
    /// Name of the NVIDIA driver profile at disable time.
    pub profile_name: String,
    /// Original own value of `RTX_HDR_ENABLE`; absent means the profile did not own it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtx_hdr_enable: Option<u32>,
    /// Original own value of RTX HDR driver flags; absent means the profile did not own it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver_flags: Option<u32>,
    /// Unix timestamp (seconds) when the backup was written.
    pub saved_at_unix_secs: u64,
}

/// A driver profile that owns at least one RTX HDR setting, returned by the
/// read-only [`list_rtx_hdr_profiles`] diagnostic helper.
///
/// Use this when path lookup cannot find a profile (or to explain why the
/// game's RTX HDR is active even though its executable did not match). The
/// values are the profile's own DWORDs, the same convention as
/// [`RtxHdrStatus`]: absent means the profile does not own that setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RtxHdrProfileCandidate {
    /// Name of the NVIDIA driver profile (for example `Base Profile` or a game title).
    pub profile_name: String,
    /// Own `RTX_HDR_ENABLE` value, if the profile sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtx_hdr_enable: Option<u32>,
    /// Own RTX HDR driver-flags value, if the profile sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver_flags: Option<u32>,
    /// True when either own setting is non-zero.
    pub enabled: bool,
    /// Executable names listed in this profile (informational, read-only).
    #[serde(default)]
    pub applications: Vec<String>,
}

// ---------------------------------------------------------------------------
// Internal state
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct SettingsState {
    rtx_hdr_enable: Option<u32>,
    driver_flags: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProfileSnapshot {
    profile_name: String,
    /// Settings owned by the matched profile (what backup/restore records).
    settings: SettingsState,
    /// Effective values: own when present, otherwise inherited from base/global.
    effective: SettingsState,
}

/// One write to the game's profile. `Some(value)` sets a DWORD; `None`
/// deletes the own setting so the game follows the global/default value again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SettingWrite {
    setting_id: u32,
    value: Option<u32>,
}

// ---------------------------------------------------------------------------
// Public functions
// ---------------------------------------------------------------------------

/// Reads the game's RTX HDR driver-profile state, including inherited
/// effective values. Never writes.
///
/// Returns `Ok(RtxHdrStatus { available: false, ... })` when an NVIDIA driver
/// interface or a matching profile is unavailable, so a UI can hide the
/// toggle. Returns `Err` for an invalid executable path or an unexpected
/// NVAPI failure.
pub fn status(executable: &Path) -> Result<RtxHdrStatus, RtxHdrError> {
    status_with(executable, &mut NvApiBackend)
}

/// Turns the game's RTX HDR driver override off after saving a backup.
///
/// `data_dir` is Sobia's app-local data directory (not necessarily an
/// existing folder); the backup is written under `<data_dir>/rtx-hdr/`.
/// The backup is persisted and verified on disk before NVAPI is asked to
/// change anything. Every setting that is effectively non-zero (own OR
/// inherited from the base/global profile) gets an own `0`; when the active
/// value was inherited this adds a per-game `0` override. Settings that are
/// already effectively off are left unchanged. If nothing is active this is a
/// no-op and any existing backup is left untouched.
///
/// This function never prompts for elevation. See [`RtxHdrError::elevation_required`].
pub fn disable(executable: &Path, data_dir: &Path) -> Result<RtxHdrResult, RtxHdrError> {
    disable_with(executable, data_dir, &mut NvApiBackend)
}

/// Restores the original profile values using [`default_data_dir`].
///
/// Prefer [`restore_from`] when the app-local data directory is available.
/// This convenience also checks `<data_dir>/backups` because Sobia's other
/// backups live there.
pub fn restore(executable: &Path) -> Result<RtxHdrResult, RtxHdrError> {
    let data_dir = default_data_dir()?;
    let primary = restore_with(executable, &data_dir, &mut NvApiBackend);
    if let Err(error) = &primary
        && error.code == RtxHdrErrorCode::BackupNotFound
    {
        let backups = data_dir.join("backups");
        return match restore_with(executable, &backups, &mut NvApiBackend) {
            Err(fallback) if fallback.code == RtxHdrErrorCode::BackupNotFound => primary,
            other => other,
        };
    }
    primary
}

/// Restores the original profile values using an explicit app-data directory.
///
/// The backup must belong to this executable and the profile currently
/// resolved for it must have the same name as at disable time. Restore writes
/// the original DWORDs back (or deletes a setting that was absent before),
/// verifies the result from a fresh DRS session, and only then removes the
/// backup file. On any failure the backup is retained for another attempt.
/// Restoring the original own state can make an inherited base/global RTX HDR
/// value effective again, because that was the game's original situation.
pub fn restore_from(executable: &Path, data_dir: &Path) -> Result<RtxHdrResult, RtxHdrError> {
    restore_with(executable, data_dir, &mut NvApiBackend)
}

/// Returns the path of the backup file for this executable and data directory.
/// The executable must exist. No NVAPI call is made.
pub fn backup_file_path(executable: &Path, data_dir: &Path) -> Result<PathBuf, RtxHdrError> {
    let executable = normalize_executable(executable)?;
    Ok(state_file_path(&executable, data_dir))
}

/// Reads and validates the saved backup for this executable, if one exists.
/// No NVAPI call is made. Useful for deciding whether to offer a Restore button.
pub fn pending_backup(
    executable: &Path,
    data_dir: &Path,
) -> Result<Option<RtxHdrBackup>, RtxHdrError> {
    let executable = normalize_executable(executable)?;
    let path = state_file_path(&executable, data_dir);
    match fs::metadata(&path) {
        Ok(_) => read_backup_file(&path, &executable).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(RtxHdrError::new(
            RtxHdrErrorCode::BackupInvalid,
            format!(
                "Sobia could not read the RTX HDR backup at {}: {error}",
                path.display()
            ),
        )),
    }
}

/// Sobia's default app-local data directory for this module's state.
///
/// On Windows this is `%LOCALAPPDATA%\io.github.yousefelsawy.sobia`, matching
/// Tauri's `app_local_data_dir()` for the identifier in `tauri.conf.json`.
/// Callers with an `AppHandle` should pass Tauri's directory explicitly to
/// [`disable`] and [`restore_from`] instead of relying on this helper.
pub fn default_data_dir() -> Result<PathBuf, RtxHdrError> {
    let local = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            RtxHdrError::new(
                RtxHdrErrorCode::DataDirectoryUnavailable,
                "Sobia could not locate the Windows local app-data folder (LOCALAPPDATA is not set). Pass the app data directory explicitly.",
            )
        })?;
    Ok(PathBuf::from(local).join(SOBIA_APP_IDENTIFIER))
}

/// Read-only diagnosis: enumerates every NVIDIA driver profile and returns
/// those that own at least one RTX HDR setting (`0x00DD48FB` or
/// `0x00432F84`), including explicit zeros and the base/global profile when it
/// carries RTX HDR values. Active profiles sort first, then by name.
///
/// Each candidate also lists the executable names registered in that profile
/// so a UI can explain which game it belongs to. This performs no writes and
/// creates no backup or state file. Most NVIDIA systems have no RTX HDR
/// settings in any profile, in which case the result is empty.
pub fn list_rtx_hdr_profiles() -> Result<Vec<RtxHdrProfileCandidate>, RtxHdrError> {
    let drs = NvDrs::open()?;
    let mut candidates = Vec::new();
    let mut index: u32 = 0;
    loop {
        let mut profile: *mut c_void = ptr::null_mut();
        // SAFETY: a live DRS session and a writable out-pointer for the handle.
        let status = unsafe { (drs.enum_profiles)(drs.session, index, &raw mut profile) };
        if status == NVAPI_END_ENUMERATION {
            break;
        }
        if status != NVAPI_OK {
            return Err(nvapi_call_failed("NvAPI_DRS_EnumProfiles", status));
        }
        if profile.is_null() {
            break;
        }
        index = index.saturating_add(1);

        let mut profile_info = NvDrsProfileV1::zeroed_with_version();
        // SAFETY: valid session/profile handles and a writable profile buffer.
        let info_status =
            unsafe { (drs.get_profile_info)(drs.session, profile, &raw mut profile_info) };
        if info_status != NVAPI_OK {
            return Err(nvapi_call_failed("NvAPI_DRS_GetProfileInfo", info_status));
        }
        let profile_name = decode_wide_string(&profile_info.profile_name);
        if profile_name.trim().is_empty() {
            continue;
        }

        let rtx_hdr_enable = drs.get_own_setting(profile, RTX_HDR_ENABLE_SETTING_ID)?;
        let driver_flags = drs.get_own_setting(profile, RTX_HDR_DRIVER_FLAGS_SETTING_ID)?;
        if rtx_hdr_enable.is_none() && driver_flags.is_none() {
            continue;
        }
        let applications = drs.profile_applications(profile)?;
        candidates.push(RtxHdrProfileCandidate {
            profile_name,
            rtx_hdr_enable,
            driver_flags,
            enabled: rtx_hdr_enable.unwrap_or(0) != 0 || driver_flags.unwrap_or(0) != 0,
            applications,
        });
    }
    candidates.sort_by(|left, right| {
        right.enabled.cmp(&left.enabled).then_with(|| {
            left.profile_name
                .to_lowercase()
                .cmp(&right.profile_name.to_lowercase())
        })
    });
    Ok(candidates)
}

// ---------------------------------------------------------------------------
// Optional elevated-helper script text (never launched or executed here)
// ---------------------------------------------------------------------------

/// Builds the text of a PowerShell script that sets RTX HDR DWORD values in
/// the named NVIDIA profile and saves the profile. Nothing is executed,
/// written to disk, or elevated by this function: a caller that has already
/// obtained explicit consent may pass the returned text to an elevated
/// `powershell.exe -EncodedCommand` (one UAC prompt) from a Tauri command.
///
/// The profile name is NOT interpolated into the script source. It is encoded
/// as UTF-8 then base64 (pure ASCII) into a PowerShell string literal and
/// decoded inside the C# helper. This avoids every PowerShell quoting rule,
/// including the smart-quote characters PowerShell accepts as delimiters
/// (U+2018/U+2019/U+201C/U+201D and friends). The ids and values are plain
/// non-negative integers generated from `u32` values.
///
/// The script uses the same `NvAPI_DRS_FindProfileByName`, `SetSetting`
/// (`0x8A2CF5F5`, legacy fallback `0x577DD202`), `SaveSettings` interface ids,
/// 12,320-byte `NVDRS_SETTING_V1` layout, and DWORD offsets as the in-process
/// writer. It only accepts the two RTX HDR setting ids. It exits `0` on
/// success and prints `SOBIA_RTX_HDR_EXIT=<status>` on every exit.
///
/// Use [`elevated_disable_script`] when a [`disable`] call returned
/// [`RtxHdrErrorCode::ElevationRequired`]; that helper derives the writes
/// from the backup that [`disable`] already persisted plus a fresh read of
/// the profile (including inherited base/global values).
pub fn elevated_write_script(
    profile_name: &str,
    writes: &[(u32, u32)],
) -> Result<String, RtxHdrError> {
    build_elevated_script(profile_name, writes, &[])
}

fn build_elevated_script(
    profile_name: &str,
    writes: &[(u32, u32)],
    delete_ids: &[u32],
) -> Result<String, RtxHdrError> {
    if profile_name.is_empty() || profile_name.encode_utf16().count() >= NVAPI_UNICODE_STRING_MAX {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::WriteFailed,
            "The NVIDIA profile name is empty or too long to pass to the elevated helper.",
        ));
    }
    if profile_name.chars().any(char::is_control) {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::WriteFailed,
            "The NVIDIA profile name contains control characters and cannot be used in an elevated helper script.",
        ));
    }
    for setting_id in writes
        .iter()
        .map(|(setting_id, _)| *setting_id)
        .chain(delete_ids.iter().copied())
    {
        if setting_id != RTX_HDR_ENABLE_SETTING_ID && setting_id != RTX_HDR_DRIVER_FLAGS_SETTING_ID
        {
            return Err(RtxHdrError::new(
                RtxHdrErrorCode::WriteFailed,
                format!(
                    "The elevated helper only supports the two RTX HDR setting ids, not 0x{setting_id:08X}."
                ),
            ));
        }
    }

    let ids = writes
        .iter()
        .map(|(setting_id, _)| format!("[uint32]{setting_id}"))
        .collect::<Vec<_>>()
        .join(", ");
    let values = writes
        .iter()
        .map(|(_, value)| format!("[uint32]{value}"))
        .collect::<Vec<_>>()
        .join(", ");
    let delete_ids = delete_ids
        .iter()
        .map(|setting_id| format!("[uint32]{setting_id}"))
        .collect::<Vec<_>>()
        .join(", ");
    let profile_name_base64 = base64_encode(profile_name.as_bytes());

    Ok(ELEVATED_WRITE_SCRIPT_TEMPLATE
        .replace("__SOBIA_PROFILE_B64__", &profile_name_base64)
        .replace("__SOBIA_IDS__", &ids)
        .replace("__SOBIA_VALUES__", &values)
        .replace("__SOBIA_DELETE_IDS__", &delete_ids))
}

/// Builds the elevated helper script for a disable that failed with
/// [`RtxHdrErrorCode::ElevationRequired`].
///
/// The writes are recomputed exactly like [`disable`]: the same effective
/// state (own or inherited from the base/global profile) is read again and
/// every setting that is still effectively non-zero gets an own `0`. This
/// includes adding a per-game `0` override for an inherited global value.
/// Run the returned script elevated only after the user explicitly agrees to
/// the UAC prompt (the caller owns launching it; this module never does).
/// After a successful run, call [`status`] to confirm the result; the backup
/// is still present and [`restore_from`] (or [`elevated_restore_script`]) can
/// put the original values back.
pub fn elevated_disable_script(executable: &Path, data_dir: &Path) -> Result<String, RtxHdrError> {
    elevated_disable_script_with(executable, data_dir, &mut NvApiBackend)
}

fn elevated_disable_script_with<B: RtxHdrBackend + ?Sized>(
    executable: &Path,
    data_dir: &Path,
    backend: &mut B,
) -> Result<String, RtxHdrError> {
    let executable = normalize_executable(executable)?;
    let backup_path = state_file_path(&executable, data_dir);
    let backup = read_backup_file(&backup_path, &executable)?;
    let snapshot = backend.inspect(&executable)?;
    if snapshot.profile_name != backup.profile_name {
        return Err(profile_mismatch_error(
            &backup.profile_name,
            &executable,
            &snapshot.profile_name,
        ));
    }
    let target = disabled_target(snapshot.settings, snapshot.effective);
    let writes = diff_settings(snapshot.settings, target);
    let set_writes: Vec<(u32, u32)> = writes
        .iter()
        .filter_map(|write| write.value.map(|value| (write.setting_id, value)))
        .collect();
    elevated_write_script(&backup.profile_name, &set_writes)
}

/// Builds the elevated helper script for a restore that needs administrator
/// rights (for example when the original profile had no driver-flags value
/// and restore must delete the `0` override that disable added).
///
/// Reads the backup and a fresh copy of the profile: originally present
/// settings are set back to their original DWORDs, and settings that were
/// originally absent are deleted from the game's own profile (so the game
/// inherits the base/global value again). Nothing is executed or elevated
/// here; the caller owns the consent prompt and launching it. After the
/// script exits `0`, call [`restore_from`] which verifies the profile and
/// consumes the backup (it should then need no further writes).
pub fn elevated_restore_script(executable: &Path, data_dir: &Path) -> Result<String, RtxHdrError> {
    elevated_restore_script_with(executable, data_dir, &mut NvApiBackend)
}

fn elevated_restore_script_with<B: RtxHdrBackend + ?Sized>(
    executable: &Path,
    data_dir: &Path,
    backend: &mut B,
) -> Result<String, RtxHdrError> {
    let executable = normalize_executable(executable)?;
    let backup_path = state_file_path(&executable, data_dir);
    let backup = read_backup_file(&backup_path, &executable)?;
    let snapshot = backend.inspect(&executable)?;
    if snapshot.profile_name != backup.profile_name {
        return Err(profile_mismatch_error(
            &backup.profile_name,
            &executable,
            &snapshot.profile_name,
        ));
    }
    let target = SettingsState {
        rtx_hdr_enable: backup.rtx_hdr_enable,
        driver_flags: backup.driver_flags,
    };
    let writes = diff_settings(snapshot.settings, target);
    let set_writes: Vec<(u32, u32)> = writes
        .iter()
        .filter_map(|write| write.value.map(|value| (write.setting_id, value)))
        .collect();
    let delete_ids: Vec<u32> = writes
        .iter()
        .filter(|write| write.value.is_none())
        .map(|write| write.setting_id)
        .collect();
    build_elevated_script(&backup.profile_name, &set_writes, &delete_ids)
}

fn profile_mismatch_error(
    backup_profile: &str,
    executable: &Path,
    current_profile: &str,
) -> RtxHdrError {
    RtxHdrError::new(
        RtxHdrErrorCode::ProfileMismatch,
        format!(
            "The saved RTX HDR backup belongs to NVIDIA profile \"{backup_profile}\", but \"{}\" currently resolves to profile \"{current_profile}\". Nothing was changed and the backup was kept.",
            executable.display()
        ),
    )
}

/// Unpadded-free standard base64 (RFC 4648) with no dependencies.
fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        encoded.push(TABLE[usize::from(first >> 2)] as char);
        encoded.push(TABLE[usize::from(((first & 0x03) << 4) | (second >> 4))] as char);
        if chunk.len() > 1 {
            encoded.push(TABLE[usize::from(((second & 0x0F) << 2) | (third >> 6))] as char);
        } else {
            encoded.push('=');
        }
        if chunk.len() > 2 {
            encoded.push(TABLE[usize::from(third & 0x3F)] as char);
        } else {
            encoded.push('=');
        }
    }
    encoded
}

/// PowerShell 5.1 script template. The caller fills the three placeholders
/// and starts it elevated at its own discretion. Keep the C# free of C# 6+
/// syntax so Windows PowerShell's `Add-Type` accepts it.
const ELEVATED_WRITE_SCRIPT_TEMPLATE: &str = r#"$ErrorActionPreference = 'Stop'

Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class SobiaRtxHdrElevated
{
    private const uint LOAD_LIBRARY_SEARCH_SYSTEM32 = 0x00000800u;

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern IntPtr LoadLibraryExW(string lpLibFileName, IntPtr hFile, uint dwFlags);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Ansi)]
    private static extern IntPtr GetProcAddress(IntPtr hModule, string lpProcName);
    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool FreeLibrary(IntPtr hModule);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate IntPtr QueryInterfaceDelegate(uint id);

    private static IntPtr nvapiModule = IntPtr.Zero;
    private static IntPtr nvapiQueryInterface = IntPtr.Zero;
    private static bool nvapiLoadAttempted = false;

    private static IntPtr QueryInterface(uint id)
    {
        if (!nvapiLoadAttempted)
        {
            nvapiLoadAttempted = true;
            string systemDirectory = Environment.SystemDirectory;
            if (systemDirectory != null && systemDirectory.Length > 0)
            {
                string dllPath = System.IO.Path.Combine(systemDirectory, "nvapi64.dll");
                nvapiModule = LoadLibraryExW(dllPath, IntPtr.Zero, LOAD_LIBRARY_SEARCH_SYSTEM32);
                if (nvapiModule != IntPtr.Zero)
                {
                    nvapiQueryInterface = GetProcAddress(nvapiModule, "nvapi_QueryInterface");
                }
            }
        }
        if (nvapiQueryInterface == IntPtr.Zero) return IntPtr.Zero;
        QueryInterfaceDelegate query = (QueryInterfaceDelegate)Marshal.GetDelegateForFunctionPointer(nvapiQueryInterface, typeof(QueryInterfaceDelegate));
        return query(id);
    }

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int NvInitialize();
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DrsCreateSession(out IntPtr session);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DrsLoadSettings(IntPtr session);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DrsSaveSettings(IntPtr session);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DrsDestroySession(IntPtr session);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DrsFindProfileByName(IntPtr session, IntPtr profileName, out IntPtr profile);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DrsSetSetting(IntPtr session, IntPtr profile, IntPtr setting, uint x, uint y);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DrsDeleteProfileSetting(IntPtr session, IntPtr profile, uint settingId);

    private static T Fn<T>(uint id) where T : class
    {
        IntPtr pointer = QueryInterface(id);
        if (pointer == IntPtr.Zero) return null;
        return Marshal.GetDelegateForFunctionPointer(pointer, typeof(T)) as T;
    }

    private static int WriteSetting(IntPtr session, IntPtr profile, uint id, uint value, DrsSetSetting setSetting)
    {
        const int size = 12320;
        IntPtr memory = Marshal.AllocHGlobal(size);
        try
        {
            for (int i = 0; i < size; i++) Marshal.WriteByte(memory, i, 0);
            Marshal.WriteInt32(memory, 0, size | (1 << 16));
            Marshal.WriteInt32(memory, 4100, unchecked((int)id));
            Marshal.WriteInt32(memory, 4104, 0);
            Marshal.WriteInt32(memory, 4108, 0);
            Marshal.WriteInt32(memory, 8220, unchecked((int)value));
            return setSetting(session, profile, memory, 0, 0);
        }
        finally
        {
            Marshal.FreeHGlobal(memory);
        }
    }

    public static int Apply(string profileNameBase64, uint[] ids, uint[] values, uint[] deleteIds)
    {
        string profileName;
        try
        {
            profileName = System.Text.Encoding.UTF8.GetString(Convert.FromBase64String(profileNameBase64));
        }
        catch (Exception)
        {
            return -1000;
        }
        if (profileName == null || profileName.Length == 0 || profileName.Length >= 2048) return -1000;
        if (ids == null || values == null || deleteIds == null || ids.Length != values.Length) return -1000;

        NvInitialize initialize = Fn<NvInitialize>(0x0150E828);
        if (initialize == null) return -1001;
        int status = initialize();
        if (status != 0) return status;

        DrsCreateSession create = Fn<DrsCreateSession>(0x0694D52E);
        DrsLoadSettings load = Fn<DrsLoadSettings>(0x375DBD6B);
        DrsSaveSettings save = Fn<DrsSaveSettings>(0xFCBC7E14);
        DrsDestroySession destroy = Fn<DrsDestroySession>(0xDAD9CFF8);
        DrsFindProfileByName findProfile = Fn<DrsFindProfileByName>(0x7E4A9A0B);
        DrsSetSetting setSetting = Fn<DrsSetSetting>(0x8A2CF5F5u);
        if (setSetting == null) setSetting = Fn<DrsSetSetting>(0x577DD202u);
        DrsDeleteProfileSetting deleteSetting = Fn<DrsDeleteProfileSetting>(0xD20D29DFu);
        if (deleteSetting == null) deleteSetting = Fn<DrsDeleteProfileSetting>(0xE4A26362u);
        if (create == null || load == null || save == null || destroy == null || findProfile == null || setSetting == null || deleteSetting == null) return -1002;

        IntPtr session;
        status = create(out session);
        if (status != 0) return status;
        status = load(session);
        if (status != 0)
        {
            destroy(session);
            return status;
        }

        IntPtr namePointer = Marshal.AllocHGlobal(4096);
        try
        {
            for (int i = 0; i < 4096; i++) Marshal.WriteByte(namePointer, i, 0);
            Marshal.Copy(profileName.ToCharArray(), 0, namePointer, profileName.Length);
            IntPtr profile;
            status = findProfile(session, namePointer, out profile);
            if (status == 0)
            {
                for (int i = 0; i < ids.Length; i++)
                {
                    status = WriteSetting(session, profile, ids[i], values[i], setSetting);
                    if (status != 0) break;
                }
                for (int i = 0; status == 0 && i < deleteIds.Length; i++)
                {
                    status = deleteSetting(session, profile, deleteIds[i]);
                    if (status == -160) status = 0;
                }
                if (status == 0) status = save(session);
            }
        }
        finally
        {
            Marshal.FreeHGlobal(namePointer);
            destroy(session);
        }
        return status;
    }
}
'@

$profileNameB64 = '__SOBIA_PROFILE_B64__'
[uint32[]]$ids = @(__SOBIA_IDS__)
[uint32[]]$values = @(__SOBIA_VALUES__)
[uint32[]]$deleteIds = @(__SOBIA_DELETE_IDS__)
$code = [SobiaRtxHdrElevated]::Apply($profileNameB64, $ids, $values, $deleteIds)
Write-Output ('SOBIA_RTX_HDR_EXIT=' + $code)
exit $code
"#;

// ---------------------------------------------------------------------------
// Simulated-backend seam (private; exercised by unit tests)
// ---------------------------------------------------------------------------

trait RtxHdrBackend {
    /// Resolve the profile for `executable` and read both own settings.
    fn inspect(&mut self, executable: &Path) -> Result<ProfileSnapshot, RtxHdrError>;

    /// Apply writes to the profile currently resolved for `executable`.
    /// Implementations must refuse if that profile's name is not
    /// `expected_profile`, and must not partially save on failure.
    fn apply(
        &mut self,
        executable: &Path,
        expected_profile: &str,
        writes: &[SettingWrite],
    ) -> Result<(), RtxHdrError>;
}

fn status_with<B: RtxHdrBackend + ?Sized>(
    executable: &Path,
    backend: &mut B,
) -> Result<RtxHdrStatus, RtxHdrError> {
    let executable = normalize_executable(executable)?;
    match backend.inspect(&executable) {
        Ok(snapshot) => {
            let settings = snapshot.settings;
            let effective = snapshot.effective;
            Ok(RtxHdrStatus {
                available: true,
                enabled: Some(settings_enabled(effective)),
                detail: Some(describe_effective_settings(
                    &snapshot.profile_name,
                    settings,
                    effective,
                )),
                profile_name: Some(snapshot.profile_name),
                rtx_hdr_enable: settings.rtx_hdr_enable,
                driver_flags: settings.driver_flags,
                effective_rtx_hdr_enable: effective.rtx_hdr_enable,
                effective_driver_flags: effective.driver_flags,
            })
        }
        Err(error)
            if matches!(
                error.code,
                RtxHdrErrorCode::NvapiUnavailable | RtxHdrErrorCode::ProfileNotFound
            ) =>
        {
            Ok(RtxHdrStatus {
                available: false,
                enabled: None,
                detail: Some(error.message),
                profile_name: None,
                rtx_hdr_enable: None,
                driver_flags: None,
                effective_rtx_hdr_enable: None,
                effective_driver_flags: None,
            })
        }
        Err(error) => Err(error),
    }
}

fn disable_with<B: RtxHdrBackend + ?Sized>(
    executable: &Path,
    data_dir: &Path,
    backend: &mut B,
) -> Result<RtxHdrResult, RtxHdrError> {
    let executable = normalize_executable(executable)?;
    let backup_path = state_file_path(&executable, data_dir);
    let initial = backend.inspect(&executable)?;
    let target = disabled_target(initial.settings, initial.effective);
    let writes = diff_settings(initial.settings, target);

    if writes.is_empty() {
        let backup_file = backup_path.is_file().then(|| path_text(&backup_path));
        return Ok(RtxHdrResult {
            action: RtxHdrAction::Disable,
            changed: false,
            detail: format!(
                "RTX HDR is already off in NVIDIA profile \"{}\"; nothing was changed.",
                initial.profile_name
            ),
            profile_name: initial.profile_name,
            backup_file,
        });
    }

    if backup_path.is_file() {
        // A previous attempt may have saved the originals and then failed to
        // write (for example, elevation was declined or the driver rejected
        // the first try). Retry the write using that original backup instead
        // of overwriting it with a possibly already modified profile state.
        let existing = read_backup_file(&backup_path, &executable)?;
        if existing.profile_name != initial.profile_name {
            return Err(with_backup_hint(
                RtxHdrError::new(
                    RtxHdrErrorCode::ProfileMismatch,
                    format!(
                        "The saved original values belong to NVIDIA profile \"{}\", but this executable now resolves to \"{}\".",
                        existing.profile_name, initial.profile_name
                    ),
                ),
                &backup_path,
            ));
        }
    } else {
        // The backup must be durable before the driver profile is touched.
        let backup = RtxHdrBackup::from_settings(
            &executable,
            &initial.profile_name,
            initial.settings,
            now_unix_seconds(),
        );
        write_backup_file(&backup_path, &backup)?;
    }

    if let Err(error) = backend.apply(&executable, &initial.profile_name, &writes) {
        return Err(with_backup_hint(error, &backup_path));
    }

    let after = match backend.inspect(&executable) {
        Ok(after) => after,
        Err(error) => return Err(with_backup_hint(error, &backup_path)),
    };
    if after.profile_name != initial.profile_name
        || after.settings != target
        || settings_enabled(after.effective)
    {
        let expected = format!(
            "own values {} with effective RTX HDR off",
            describe_settings(&initial.profile_name, target)
        );
        let actual =
            describe_effective_settings(&after.profile_name, after.settings, after.effective);
        return Err(with_backup_hint(
            RtxHdrError::new(
                RtxHdrErrorCode::VerificationFailed,
                format!(
                    "The NVIDIA driver did not keep the requested RTX HDR change. Expected {expected}; the fresh read returned {actual}."
                ),
            ),
            &backup_path,
        ));
    }

    let inherited_override = (initial.settings.rtx_hdr_enable.is_none()
        && initial.effective.rtx_hdr_enable.unwrap_or(0) != 0)
        || (initial.settings.driver_flags.is_none()
            && initial.effective.driver_flags.unwrap_or(0) != 0);
    let detail = if inherited_override {
        format!(
            "Disabled RTX HDR for NVIDIA profile \"{}\" by adding a per-game 0 override for the inherited global value. The original profile values are saved and can be restored.",
            after.profile_name
        )
    } else {
        format!(
            "Disabled RTX HDR in NVIDIA profile \"{}\". The original values are saved and can be restored.",
            after.profile_name
        )
    };
    Ok(RtxHdrResult {
        action: RtxHdrAction::Disable,
        changed: true,
        detail,
        profile_name: after.profile_name,
        backup_file: Some(path_text(&backup_path)),
    })
}

fn restore_with<B: RtxHdrBackend + ?Sized>(
    executable: &Path,
    data_dir: &Path,
    backend: &mut B,
) -> Result<RtxHdrResult, RtxHdrError> {
    let executable = normalize_executable(executable)?;
    let backup_path = state_file_path(&executable, data_dir);
    let backup = read_backup_file(&backup_path, &executable)?;
    let target = SettingsState {
        rtx_hdr_enable: backup.rtx_hdr_enable,
        driver_flags: backup.driver_flags,
    };

    let initial = backend.inspect(&executable)?;
    if initial.profile_name != backup.profile_name {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::ProfileMismatch,
            format!(
                "The saved RTX HDR backup belongs to NVIDIA profile \"{}\", but \"{}\" currently resolves to profile \"{}\". Nothing was changed and the backup was kept.",
                backup.profile_name,
                executable.display(),
                initial.profile_name
            ),
        ));
    }

    let writes = diff_settings(initial.settings, target);
    if !writes.is_empty() {
        if let Err(error) = backend.apply(&executable, &backup.profile_name, &writes) {
            return Err(with_backup_hint(error, &backup_path));
        }
        let after = match backend.inspect(&executable) {
            Ok(after) => after,
            Err(error) => return Err(with_backup_hint(error, &backup_path)),
        };
        if after.profile_name != backup.profile_name || after.settings != target {
            let expected = describe_settings(&backup.profile_name, target);
            let actual = describe_settings(&after.profile_name, after.settings);
            return Err(with_backup_hint(
                RtxHdrError::new(
                    RtxHdrErrorCode::VerificationFailed,
                    format!(
                        "The NVIDIA driver did not keep the restored RTX HDR values. Expected {expected}; the fresh read returned {actual}."
                    ),
                ),
                &backup_path,
            ));
        }
    }

    if let Err(error) = fs::remove_file(&backup_path) {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::BackupRemoveFailed,
            format!(
                "The RTX HDR settings in NVIDIA profile \"{}\" were restored, but the consumed backup file could not be removed ({}): {error}. It is safe to delete that file manually.",
                backup.profile_name,
                backup_path.display()
            ),
        ));
    }

    let detail = if writes.is_empty() {
        format!(
            "The original RTX HDR settings in NVIDIA profile \"{}\" were already in place; the backup was removed.",
            backup.profile_name
        )
    } else {
        format!(
            "Restored the original RTX HDR settings in NVIDIA profile \"{}\" and removed the backup.",
            backup.profile_name
        )
    };
    Ok(RtxHdrResult {
        action: RtxHdrAction::Restore,
        changed: !writes.is_empty(),
        detail,
        profile_name: backup.profile_name,
        backup_file: Some(path_text(&backup_path)),
    })
}

// ---------------------------------------------------------------------------
// Pure state helpers
// ---------------------------------------------------------------------------

/// Own values that make this profile's EFFECTIVE RTX HDR state off.
///
/// When a value is inherited from the base/global profile (own absent,
/// effective non-zero), disable adds an explicit own `0` so the profile no
/// longer inherits the active global toggle. The backup still records the
/// original own state (`None`), so restore deletes that override again.
fn disabled_target(own: SettingsState, effective: SettingsState) -> SettingsState {
    SettingsState {
        rtx_hdr_enable: if effective.rtx_hdr_enable.unwrap_or(0) != 0 {
            Some(0)
        } else {
            own.rtx_hdr_enable
        },
        driver_flags: if effective.driver_flags.unwrap_or(0) != 0 {
            Some(0)
        } else {
            own.driver_flags
        },
    }
}

fn diff_settings(current: SettingsState, target: SettingsState) -> Vec<SettingWrite> {
    let mut writes = Vec::new();
    for (setting_id, current, target) in [
        (
            RTX_HDR_ENABLE_SETTING_ID,
            current.rtx_hdr_enable,
            target.rtx_hdr_enable,
        ),
        (
            RTX_HDR_DRIVER_FLAGS_SETTING_ID,
            current.driver_flags,
            target.driver_flags,
        ),
    ] {
        if current != target {
            writes.push(SettingWrite {
                setting_id,
                value: target,
            });
        }
    }
    writes
}

fn describe_settings(profile_name: &str, settings: SettingsState) -> String {
    if settings.rtx_hdr_enable.is_none() && settings.driver_flags.is_none() {
        return format!(
            "NVIDIA profile \"{profile_name}\": no per-game RTX HDR enable value or driver flags are set."
        );
    }
    format!(
        "NVIDIA profile \"{profile_name}\": RTX HDR enable = {}, driver flags = {}.",
        describe_value(settings.rtx_hdr_enable),
        describe_value(settings.driver_flags)
    )
}

fn settings_enabled(effective: SettingsState) -> bool {
    effective.rtx_hdr_enable.unwrap_or(0) != 0 || effective.driver_flags.unwrap_or(0) != 0
}

fn describe_effective_settings(
    profile_name: &str,
    own: SettingsState,
    effective: SettingsState,
) -> String {
    if !settings_enabled(effective) {
        if effective.rtx_hdr_enable.is_none() && effective.driver_flags.is_none() {
            return format!(
                "NVIDIA profile \"{profile_name}\": no RTX HDR enable value or driver flags are set (inherited or own); RTX HDR is off."
            );
        }
        return format!(
            "NVIDIA profile \"{profile_name}\": RTX HDR is off (RTX HDR enable = {}, driver flags = {}).",
            describe_effective_value(own.rtx_hdr_enable, effective.rtx_hdr_enable),
            describe_effective_value(own.driver_flags, effective.driver_flags)
        );
    }
    format!(
        "NVIDIA profile \"{profile_name}\": RTX HDR is on (RTX HDR enable = {}, driver flags = {}).",
        describe_effective_value(own.rtx_hdr_enable, effective.rtx_hdr_enable),
        describe_effective_value(own.driver_flags, effective.driver_flags)
    )
}

fn describe_effective_value(own: Option<u32>, effective: Option<u32>) -> String {
    match (own, effective) {
        (_, None) => "not set".to_owned(),
        (Some(own), Some(effective)) if own == effective => format!("0x{effective:08X} (own)"),
        (None, Some(effective)) => {
            format!("0x{effective:08X} (inherited from the global/base profile)")
        }
        (Some(own), Some(effective)) => {
            format!("0x{effective:08X} (effective; own value 0x{own:08X})")
        }
    }
}

fn describe_value(value: Option<u32>) -> String {
    match value {
        Some(value) => format!("0x{value:08X}"),
        None => "not set".to_owned(),
    }
}

fn with_backup_hint(mut error: RtxHdrError, backup_path: &Path) -> RtxHdrError {
    error.message = format!(
        "{} The original settings remain backed up at {}.",
        error.message.trim_end(),
        backup_path.display()
    );
    error
}

fn now_unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

impl RtxHdrBackup {
    fn from_settings(
        executable: &Path,
        profile_name: &str,
        settings: SettingsState,
        saved_at_unix_secs: u64,
    ) -> Self {
        Self {
            schema_version: RTX_HDR_BACKUP_SCHEMA_VERSION,
            executable_path: path_text(executable),
            profile_name: profile_name.to_owned(),
            rtx_hdr_enable: settings.rtx_hdr_enable,
            driver_flags: settings.driver_flags,
            saved_at_unix_secs,
        }
    }
}

// ---------------------------------------------------------------------------
// Paths, hashing and persistence
// ---------------------------------------------------------------------------

fn normalize_executable(executable: &Path) -> Result<PathBuf, RtxHdrError> {
    let absolute = std::path::absolute(executable).map_err(|error| {
        RtxHdrError::new(
            RtxHdrErrorCode::InvalidExecutable,
            format!(
                "Sobia could not resolve the game executable path \"{}\": {error}",
                executable.display()
            ),
        )
    })?;
    if !absolute.is_file() {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::InvalidExecutable,
            format!(
                "\"{}\" is not an existing game executable file.",
                absolute.display()
            ),
        ));
    }
    if absolute.to_str().is_none() {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::InvalidExecutable,
            "The game executable path contains characters that are not valid Unicode.",
        ));
    }
    Ok(absolute)
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Case-insensitive key used for the backup filename and ownership check.
fn path_key(path: &Path) -> String {
    normalize_path_text(&path.to_string_lossy())
}

fn normalize_path_text(value: &str) -> String {
    value.replace('/', "\\").to_lowercase()
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn sanitized_stem(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map_or_else(String::new, |value| value.to_string_lossy().into_owned());
    let mut cleaned = String::new();
    for character in stem.chars() {
        if character.is_ascii_alphanumeric() {
            cleaned.push(character.to_ascii_lowercase());
        } else if !cleaned.is_empty() && !cleaned.ends_with('-') {
            cleaned.push('-');
        }
    }
    let cleaned = cleaned.trim_matches('-');
    let cleaned: String = cleaned.chars().take(40).collect();
    if cleaned.is_empty() {
        "game".to_owned()
    } else {
        cleaned
    }
}

fn state_file_path(executable: &Path, data_dir: &Path) -> PathBuf {
    let key = path_key(executable);
    let hash = fnv1a64(key.as_bytes());
    let stem = sanitized_stem(executable);
    data_dir
        .join(RTX_HDR_STATE_SUBDIR)
        .join(format!("{stem}-{hash:016x}.json"))
}

const MAX_BACKUP_BYTES: u64 = 64 * 1024;

fn backup_not_found(path: &Path) -> RtxHdrError {
    RtxHdrError::new(
        RtxHdrErrorCode::BackupNotFound,
        format!(
            "No RTX HDR backup was found at {}. Use Disable first, or pass the same app-local data directory that was used for Disable.",
            path.display()
        ),
    )
}

fn write_backup_file(path: &Path, backup: &RtxHdrBackup) -> Result<(), RtxHdrError> {
    let parent = path.parent().ok_or_else(|| {
        RtxHdrError::new(
            RtxHdrErrorCode::BackupWriteFailed,
            format!("Cannot determine the backup folder for {}.", path.display()),
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        RtxHdrError::new(
            RtxHdrErrorCode::BackupWriteFailed,
            format!(
                "Sobia could not create the RTX HDR backup folder {}: {error}",
                parent.display()
            ),
        )
    })?;

    let json = serde_json::to_vec_pretty(backup).map_err(|error| {
        RtxHdrError::new(
            RtxHdrErrorCode::BackupWriteFailed,
            format!("Sobia could not serialize the RTX HDR backup: {error}"),
        )
    })?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let temporary = parent.join(format!(".rtx-hdr-{}-{stamp}.tmp", std::process::id()));
    let result = (|| -> io::Result<()> {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(&json)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::BackupWriteFailed,
            format!(
                "Sobia could not save the RTX HDR backup at {}: {error}. No driver setting was changed.",
                path.display()
            ),
        ));
    }
    Ok(())
}

fn read_backup_file(path: &Path, executable: &Path) -> Result<RtxHdrBackup, RtxHdrError> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(backup_not_found(path));
        }
        Err(error) => {
            return Err(RtxHdrError::new(
                RtxHdrErrorCode::BackupInvalid,
                format!(
                    "Sobia could not read the RTX HDR backup at {}: {error}",
                    path.display()
                ),
            ));
        }
    };
    if metadata.len() > MAX_BACKUP_BYTES {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::BackupInvalid,
            format!(
                "The RTX HDR backup at {} is larger than the supported {MAX_BACKUP_BYTES}-byte limit and was not used.",
                path.display()
            ),
        ));
    }
    let text = fs::read_to_string(path).map_err(|error| {
        RtxHdrError::new(
            RtxHdrErrorCode::BackupInvalid,
            format!(
                "Sobia could not read the RTX HDR backup at {}: {error}",
                path.display()
            ),
        )
    })?;
    let backup: RtxHdrBackup = serde_json::from_str(&text).map_err(|error| {
        RtxHdrError::new(
            RtxHdrErrorCode::BackupInvalid,
            format!(
                "The RTX HDR backup at {} is not valid JSON or is incomplete: {error}",
                path.display()
            ),
        )
    })?;
    validate_backup(&backup, executable, path)?;
    Ok(backup)
}

fn validate_backup(
    backup: &RtxHdrBackup,
    executable: &Path,
    path: &Path,
) -> Result<(), RtxHdrError> {
    if backup.schema_version != RTX_HDR_BACKUP_SCHEMA_VERSION {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::BackupInvalid,
            format!(
                "The RTX HDR backup at {} uses schema version {}, but this Sobia build understands version {}. It was not used.",
                path.display(),
                backup.schema_version,
                RTX_HDR_BACKUP_SCHEMA_VERSION
            ),
        ));
    }
    if backup.profile_name.trim().is_empty() {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::BackupInvalid,
            format!(
                "The RTX HDR backup at {} has no NVIDIA profile name and was not used.",
                path.display()
            ),
        ));
    }
    if backup.executable_path.trim().is_empty()
        || normalize_path_text(&backup.executable_path) != path_key(executable)
    {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::BackupInvalid,
            format!(
                "The RTX HDR backup at {} belongs to a different executable (\"{}\") and was not used for \"{}\".",
                path.display(),
                backup.executable_path,
                executable.display()
            ),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// NVAPI DRS binary layouts (pure, unit-tested)
// ---------------------------------------------------------------------------

const NVAPI_UNICODE_STRING_MAX: usize = 2048;
const NVDRS_SETTING_V1_SIZE: usize = 12_320;
const NVDRS_SETTING_ID_OFFSET: usize = 4_100;
const NVDRS_SETTING_TYPE_OFFSET: usize = 4_104;
const NVDRS_SETTING_LOCATION_OFFSET: usize = 4_108;
const NVDRS_SETTING_CURRENT_VALUE_OFFSET: usize = 8_220;

/// `MAKE_NVAPI_VERSION(NVDRS_SETTING_V1, 1)`: `sizeof = 12320`, so version is
/// `12320 | (1 << 16)`.
const NVDRS_SETTING_V1_VERSION: u32 = 0x0001_3020;
/// `MAKE_NVAPI_VERSION(NVDRS_APPLICATION_V4, 4)`: `sizeof = 20492` (the
/// header's `#pragma pack(push, 8)` caps alignment; it does not round the
/// struct up to a multiple of 8).
const NVDRS_APPLICATION_V4_VERSION: u32 = 0x0004_500C;
/// `MAKE_NVAPI_VERSION(NVDRS_PROFILE_V1, 1)`: `sizeof = 4116`.
const NVDRS_PROFILE_V1_VERSION: u32 = 0x0001_1014;

const NVDRS_DWORD_TYPE: u32 = 0;
const NVDRS_CURRENT_PROFILE_LOCATION: u32 = 0;

/// A full `NVDRS_SETTING_V1` buffer. Field offsets come from NVAPI's packed
/// header and are used directly instead of mirroring 4 KB fixed strings; this
/// removes any Rust/C padding ambiguity while keeping every offset pinned by
/// tests.
#[repr(C, align(8))]
struct NvDrsSettingV1 {
    raw: [u8; NVDRS_SETTING_V1_SIZE],
}

impl NvDrsSettingV1 {
    fn zeroed_with_version() -> Self {
        let mut setting = Self {
            raw: [0_u8; NVDRS_SETTING_V1_SIZE],
        };
        write_u32(&mut setting.raw, 0, NVDRS_SETTING_V1_VERSION);
        setting
    }

    /// Builds the DWORD setting structure RHI passes to `NvAPI_DRS_SetSetting`.
    fn encode_dword(setting_id: u32, value: u32) -> Self {
        let mut setting = Self::zeroed_with_version();
        write_u32(&mut setting.raw, NVDRS_SETTING_ID_OFFSET, setting_id);
        write_u32(
            &mut setting.raw,
            NVDRS_SETTING_TYPE_OFFSET,
            NVDRS_DWORD_TYPE,
        );
        write_u32(
            &mut setting.raw,
            NVDRS_SETTING_LOCATION_OFFSET,
            NVDRS_CURRENT_PROFILE_LOCATION,
        );
        write_u32(&mut setting.raw, NVDRS_SETTING_CURRENT_VALUE_OFFSET, value);
        setting
    }
}

/// `NVDRS_APPLICATION_V4`: five 2048-unit strings, a flags word, and the
/// command line. `#[repr(C)]` gives the same 4-byte alignment and 20492-byte
/// size as the C header under `#pragma pack(push, 8)`; the version word is
/// `20492 | (4 << 16)`.
#[repr(C)]
struct NvDrsApplicationV4 {
    version: u32,
    is_predefined: u32,
    app_name: [u16; NVAPI_UNICODE_STRING_MAX],
    user_friendly_name: [u16; NVAPI_UNICODE_STRING_MAX],
    launcher: [u16; NVAPI_UNICODE_STRING_MAX],
    file_in_folder: [u16; NVAPI_UNICODE_STRING_MAX],
    flags: u32,
    command_line: [u16; NVAPI_UNICODE_STRING_MAX],
}

impl NvDrsApplicationV4 {
    fn zeroed_with_version() -> Self {
        Self {
            version: NVDRS_APPLICATION_V4_VERSION,
            is_predefined: 0,
            app_name: [0_u16; NVAPI_UNICODE_STRING_MAX],
            user_friendly_name: [0_u16; NVAPI_UNICODE_STRING_MAX],
            launcher: [0_u16; NVAPI_UNICODE_STRING_MAX],
            file_in_folder: [0_u16; NVAPI_UNICODE_STRING_MAX],
            flags: 0,
            command_line: [0_u16; NVAPI_UNICODE_STRING_MAX],
        }
    }
}

/// `NVDRS_PROFILE_V1`: version, 2048-unit name, then three DWORDs and one
/// bitfield DWORD. A C compiler sizes this at 4116 bytes (4-byte alignment),
/// so the version word is `4116 | (1 << 16)`; rounding the struct to 8 bytes
/// makes NVAPI return `NVAPI_INCOMPATIBLE_STRUCT_VERSION` (-9).
#[repr(C)]
struct NvDrsProfileV1 {
    version: u32,
    profile_name: [u16; NVAPI_UNICODE_STRING_MAX],
    gpu_support: u32,
    is_predefined: u32,
    num_of_apps: u32,
    num_of_settings: u32,
}

impl NvDrsProfileV1 {
    fn zeroed_with_version() -> Self {
        Self {
            version: NVDRS_PROFILE_V1_VERSION,
            profile_name: [0_u16; NVAPI_UNICODE_STRING_MAX],
            gpu_support: 0,
            is_predefined: 0,
            num_of_apps: 0,
            num_of_settings: 0,
        }
    }
}

fn write_u32(raw: &mut [u8], offset: usize, value: u32) {
    if let Some(slot) = raw.get_mut(offset..offset + 4) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn read_u32(raw: &[u8], offset: usize) -> Option<u32> {
    let bytes: [u8; 4] = raw.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

/// Interprets an `NVDRS_SETTING_V1` buffer returned by `NvAPI_DRS_GetSetting`.
///
/// Returns `(effective, own)`. `effective` includes a value inherited from the
/// base/global profile when the current profile has none of its own; `own` is
/// `Some` only when the value is stored on the current profile
/// (`settingLocation == 0`). Both are `None` for `SETTING_NOT_FOUND` (handled
/// by the caller). `Err(UnsupportedSettingType)` means a non-DWORD value for
/// the id; the module refuses to reason about or overwrite a type it does not
/// understand.
fn decode_setting(raw: &[u8]) -> Result<(Option<u32>, Option<u32>), RtxHdrError> {
    if raw.len() < NVDRS_SETTING_V1_SIZE {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::NvapiCallFailed,
            "NVAPI returned a truncated setting buffer.",
        ));
    }
    let setting_id = read_u32(raw, NVDRS_SETTING_ID_OFFSET).ok_or_else(truncated_setting)?;
    let setting_type = read_u32(raw, NVDRS_SETTING_TYPE_OFFSET).ok_or_else(truncated_setting)?;
    let location = read_u32(raw, NVDRS_SETTING_LOCATION_OFFSET).ok_or_else(truncated_setting)?;
    if setting_type != NVDRS_DWORD_TYPE {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::UnsupportedSettingType,
            format!(
                "NVIDIA setting 0x{setting_id:08X} is not a DWORD (type {setting_type}); Sobia did not modify it."
            ),
        ));
    }
    let value = read_u32(raw, NVDRS_SETTING_CURRENT_VALUE_OFFSET).ok_or_else(truncated_setting)?;
    if location == NVDRS_CURRENT_PROFILE_LOCATION {
        Ok((Some(value), Some(value)))
    } else {
        Ok((Some(value), None))
    }
}

fn truncated_setting() -> RtxHdrError {
    RtxHdrError::new(
        RtxHdrErrorCode::NvapiCallFailed,
        "NVAPI returned a truncated NVDRS_SETTING_V1 buffer.",
    )
}

/// Copies a Rust string into NVAPI's fixed `NvAPI_UnicodeString`
/// (`NvU16[2048]`), returning `None` if it does not fit with a terminating NUL.
fn fixed_wide(value: &str) -> Option<[u16; NVAPI_UNICODE_STRING_MAX]> {
    let units: Vec<u16> = value.encode_utf16().collect();
    if units.len() >= NVAPI_UNICODE_STRING_MAX {
        return None;
    }
    let mut buffer = [0_u16; NVAPI_UNICODE_STRING_MAX];
    buffer[..units.len()].copy_from_slice(&units);
    Some(buffer)
}

/// Decodes a NUL-terminated UTF-16 NVAPI fixed string.
fn decode_wide_string(buffer: &[u16]) -> String {
    let length = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

// ---------------------------------------------------------------------------
// NVAPI FFI: loaded dynamically and only for the duration of one call
// ---------------------------------------------------------------------------

type QueryInterfaceFn = unsafe extern "C" fn(u32) -> *mut c_void;
type NvInitializeFn = unsafe extern "C" fn() -> i32;
type DrsCreateSessionFn = unsafe extern "C" fn(*mut *mut c_void) -> i32;
type DrsDestroySessionFn = unsafe extern "C" fn(*mut c_void) -> i32;
type DrsLoadSettingsFn = unsafe extern "C" fn(*mut c_void) -> i32;
type DrsSaveSettingsFn = unsafe extern "C" fn(*mut c_void) -> i32;
type DrsFindApplicationByNameFn =
    unsafe extern "C" fn(*mut c_void, *const u16, *mut *mut c_void, *mut NvDrsApplicationV4) -> i32;
type DrsFindProfileByNameFn =
    unsafe extern "C" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32;
type DrsGetProfileInfoFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut NvDrsProfileV1) -> i32;
type DrsGetSettingFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut NvDrsSettingV1, *mut u32) -> i32;
type DrsSetSettingFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut NvDrsSettingV1, u32, u32) -> i32;
type DrsDeleteProfileSettingFn = unsafe extern "C" fn(*mut c_void, *mut c_void, u32) -> i32;
type DrsEnumProfilesFn = unsafe extern "C" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
type DrsEnumApplicationsFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut u32, *mut NvDrsApplicationV4) -> i32;

// Interface ids. Modern ids and signatures follow RenoDX Commander's raw
// NVAPI code; legacy fallbacks follow NvAPIWrapper's FunctionId table.
const NVAPI_INITIALIZE_ID: u32 = 0x0150_E828;
const NVAPI_DRS_CREATE_SESSION_ID: u32 = 0x0694_D52E;
const NVAPI_DRS_DESTROY_SESSION_ID: u32 = 0xDAD9_CFF8;
const NVAPI_DRS_LOAD_SETTINGS_ID: u32 = 0x375D_BD6B;
const NVAPI_DRS_SAVE_SETTINGS_ID: u32 = 0xFCBC_7E14;
const NVAPI_DRS_FIND_APPLICATION_BY_NAME_ID: u32 = 0xEEE5_66B2;
const NVAPI_DRS_FIND_PROFILE_BY_NAME_ID: u32 = 0x7E4A_9A0B;
const NVAPI_DRS_GET_PROFILE_INFO_ID: u32 = 0x61CD_6FD6;
const NVAPI_DRS_ENUM_PROFILES_ID: u32 = 0xBC37_1EE0;
const NVAPI_DRS_ENUM_APPLICATIONS_ID: u32 = 0x7FA2_173A;
const NVAPI_DRS_GET_SETTING_ID: u32 = 0xEA99_498D;
const NVAPI_DRS_GET_SETTING_LEGACY_ID: u32 = 0x73BF_8338;
const NVAPI_DRS_SET_SETTING_ID: u32 = 0x8A2C_F5F5;
const NVAPI_DRS_SET_SETTING_LEGACY_ID: u32 = 0x577D_D202;
const NVAPI_DRS_DELETE_PROFILE_SETTING_ID: u32 = 0xD20D_29DF;
const NVAPI_DRS_DELETE_PROFILE_SETTING_LEGACY_ID: u32 = 0xE4A2_6362;

// NVAPI status values (NvAPIWrapper Status enum / nvapi.h).
const NVAPI_OK: i32 = 0;
const NVAPI_END_ENUMERATION: i32 = -7;
const NVAPI_INVALID_USER_PRIVILEGE: i32 = -137;
const NVAPI_SETTING_NOT_FOUND: i32 = -160;
const NVAPI_PROFILE_NOT_FOUND: i32 = -163;
const NVAPI_EXECUTABLE_NOT_FOUND: i32 = -166;
const NVAPI_ACCESS_DENIED: i32 = -175;
const NVAPI_EXECUTABLE_PATH_IS_AMBIGUOUS: i32 = -182;

#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "LoadLibraryExW"]
    fn load_library_ex_w(file_name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    #[link_name = "GetSystemDirectoryW"]
    fn get_system_directory_w(buffer: *mut u16, size: u32) -> u32;
    #[link_name = "GetProcAddress"]
    fn get_proc_address(
        module: *mut c_void,
        procedure_name: *const std::ffi::c_char,
    ) -> *mut c_void;
    #[link_name = "FreeLibrary"]
    fn free_library(module: *mut c_void) -> i32;
}

fn wide_z(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `LOAD_LIBRARY_SEARCH_SYSTEM32`: restrict `LoadLibraryExW`'s search to
/// `%SystemRoot%\System32` (no application directory, current directory, or
/// `PATH` lookup). The absolute System32 path is still supplied explicitly.
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

/// Builds the absolute, NUL-terminated `%SystemRoot%\System32\nvapi64.dll`
/// path from Win32 `GetSystemDirectoryW`, never from the environment or the
/// current directory. That prevents DLL planting beside a per-user install.
fn system32_nvapi_path() -> Result<Vec<u16>, RtxHdrError> {
    const BUFFER_LEN: usize = 512;
    let mut buffer = [0_u16; BUFFER_LEN];
    // SAFETY: `buffer` is writable for BUFFER_LEN UTF-16 units.
    let length = unsafe {
        get_system_directory_w(
            buffer.as_mut_ptr(),
            u32::try_from(BUFFER_LEN).unwrap_or(u32::MAX),
        )
    };
    let Ok(length) = usize::try_from(length) else {
        return Err(system_directory_unavailable());
    };
    if length == 0 || length >= BUFFER_LEN {
        return Err(system_directory_unavailable());
    }
    let mut path: Vec<u16> = buffer[..length].to_vec();
    if path.last() != Some(&u16::from(b'\\')) {
        path.push(u16::from(b'\\'));
    }
    path.extend(wide_z("nvapi64.dll"));
    Ok(path)
}

fn system_directory_unavailable() -> RtxHdrError {
    RtxHdrError::new(
        RtxHdrErrorCode::NvapiUnavailable,
        "Sobia could not resolve the Windows System32 directory (GetSystemDirectoryW failed).",
    )
}

struct NvApiLibrary {
    module: *mut c_void,
}

impl NvApiLibrary {
    fn load() -> Result<Self, RtxHdrError> {
        let dll_path = system32_nvapi_path()?;
        // SAFETY: `dll_path` is an absolute, NUL-terminated System32 path that
        // stays alive for the call; the search flags exclude the application
        // directory, the current directory, and PATH.
        let module = unsafe {
            load_library_ex_w(
                dll_path.as_ptr(),
                ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return Err(RtxHdrError::new(
                RtxHdrErrorCode::NvapiUnavailable,
                "NVIDIA's driver interface (nvapi64.dll) could not be loaded from the Windows System32 directory. An NVIDIA GPU with its driver installed is required for RTX HDR driver-profile control.",
            ));
        }
        Ok(Self { module })
    }

    fn query_interface(&self) -> Result<QueryInterfaceFn, RtxHdrError> {
        // SAFETY: the module handle is valid for `self`'s lifetime and the
        // procedure name is a static NUL-terminated ASCII string.
        let pointer = unsafe { get_proc_address(self.module, c"nvapi_QueryInterface".as_ptr()) };
        if pointer.is_null() {
            return Err(RtxHdrError::new(
                RtxHdrErrorCode::NvapiUnavailable,
                "nvapi64.dll does not export nvapi_QueryInterface.",
            ));
        }
        // SAFETY: a non-null GetProcAddress result for nvapi_QueryInterface is
        // an `unsafe extern "C" fn(u32) -> *mut c_void` for this DLL.
        Ok(unsafe { std::mem::transmute_copy::<*mut c_void, QueryInterfaceFn>(&pointer) })
    }
}

impl Drop for NvApiLibrary {
    fn drop(&mut self) {
        // SAFETY: `module` came from LoadLibraryExW and is freed exactly once.
        unsafe {
            free_library(self.module);
        }
    }
}

struct NvApi {
    _library: NvApiLibrary,
    query_interface: QueryInterfaceFn,
}

/// Reads an interface pointer from `nvapi_QueryInterface` and reinterprets it
/// as the cdecl function pointer NVAPI documents for that id.
///
/// # Safety
///
/// `T` must be the exact function-pointer type for the interface `id`, and
/// `query_interface` must be a valid pointer returned by `nvapi_QueryInterface`.
unsafe fn query_function<T: Copy>(
    query_interface: QueryInterfaceFn,
    id: u32,
    name: &str,
) -> Result<T, RtxHdrError> {
    // SAFETY: the caller guarantees `query_interface` is valid.
    let pointer = unsafe { query_interface(id) };
    if pointer.is_null() {
        return Err(RtxHdrError::new(
            RtxHdrErrorCode::NvapiUnavailable,
            format!(
                "The installed NVIDIA driver does not provide {name} (interface 0x{id:08X}). Update the NVIDIA driver and retry."
            ),
        ));
    }
    assert!(
        size_of::<T>() == size_of::<*mut c_void>(),
        "NVAPI interface {name} has an unexpected function-pointer size"
    );
    // SAFETY: `pointer` is non-null, `T` is the documented function-pointer
    // type for this interface, and both are pointer-sized.
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&pointer) })
}

fn optional_function<T: Copy>(
    query_interface: QueryInterfaceFn,
    ids: &[u32],
    name: &str,
) -> Option<T> {
    for id in ids {
        // SAFETY: query_interface is obtained from nvapi_QueryInterface.
        let pointer = unsafe { query_interface(*id) };
        if !pointer.is_null() {
            assert!(
                size_of::<T>() == size_of::<*mut c_void>(),
                "NVAPI interface {name} has an unexpected function-pointer size"
            );
            // SAFETY: non-null NVAPI interface pointer of the documented type.
            return Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&pointer) });
        }
    }
    None
}

impl NvApi {
    fn load() -> Result<Self, RtxHdrError> {
        let library = NvApiLibrary::load()?;
        let query_interface = library.query_interface()?;
        // SAFETY: `query_interface` came from the loaded nvapi64.dll.
        let initialize: NvInitializeFn =
            unsafe { query_function(query_interface, NVAPI_INITIALIZE_ID, "NvAPI_Initialize")? };
        // SAFETY: valid NvAPI_Initialize pointer, no arguments.
        let status = unsafe { initialize() };
        if status != NVAPI_OK {
            return Err(RtxHdrError::new(
                RtxHdrErrorCode::NvapiUnavailable,
                format!(
                    "NvAPI_Initialize failed with NVAPI status {status}. An NVIDIA GPU and a working NVIDIA driver are required."
                ),
            )
            .with_status(status));
        }
        Ok(Self {
            _library: library,
            query_interface,
        })
    }
}

/// One loaded DRS session. All methods are synchronous and single-use; the
/// session is destroyed when this value is dropped.
struct NvDrs {
    _api: NvApi,
    session: *mut c_void,
    destroy_session: DrsDestroySessionFn,
    save_settings: DrsSaveSettingsFn,
    find_application: DrsFindApplicationByNameFn,
    find_profile: DrsFindProfileByNameFn,
    get_profile_info: DrsGetProfileInfoFn,
    enum_profiles: DrsEnumProfilesFn,
    enum_applications: DrsEnumApplicationsFn,
    get_setting: DrsGetSettingFn,
    set_setting: DrsSetSettingFn,
    delete_setting: DrsDeleteProfileSettingFn,
}

impl NvDrs {
    fn open() -> Result<Self, RtxHdrError> {
        let api = NvApi::load()?;
        let query = api.query_interface;
        // SAFETY: all function-pointer types below match the interface ids
        // documented by NVAPI and the raw NVAPI code in RenoDX Commander.
        let create_session: DrsCreateSessionFn = unsafe {
            query_function(
                query,
                NVAPI_DRS_CREATE_SESSION_ID,
                "NvAPI_DRS_CreateSession",
            )?
        };
        let destroy_session: DrsDestroySessionFn = unsafe {
            query_function(
                query,
                NVAPI_DRS_DESTROY_SESSION_ID,
                "NvAPI_DRS_DestroySession",
            )?
        };
        let load_settings: DrsLoadSettingsFn =
            unsafe { query_function(query, NVAPI_DRS_LOAD_SETTINGS_ID, "NvAPI_DRS_LoadSettings")? };
        let save_settings: DrsSaveSettingsFn =
            unsafe { query_function(query, NVAPI_DRS_SAVE_SETTINGS_ID, "NvAPI_DRS_SaveSettings")? };
        let find_application: DrsFindApplicationByNameFn = unsafe {
            query_function(
                query,
                NVAPI_DRS_FIND_APPLICATION_BY_NAME_ID,
                "NvAPI_DRS_FindApplicationByName",
            )?
        };
        let find_profile: DrsFindProfileByNameFn = unsafe {
            query_function(
                query,
                NVAPI_DRS_FIND_PROFILE_BY_NAME_ID,
                "NvAPI_DRS_FindProfileByName",
            )?
        };
        let get_profile_info: DrsGetProfileInfoFn = unsafe {
            query_function(
                query,
                NVAPI_DRS_GET_PROFILE_INFO_ID,
                "NvAPI_DRS_GetProfileInfo",
            )?
        };
        let enum_profiles: DrsEnumProfilesFn =
            unsafe { query_function(query, NVAPI_DRS_ENUM_PROFILES_ID, "NvAPI_DRS_EnumProfiles")? };
        let enum_applications: DrsEnumApplicationsFn = unsafe {
            query_function(
                query,
                NVAPI_DRS_ENUM_APPLICATIONS_ID,
                "NvAPI_DRS_EnumApplications",
            )?
        };
        let get_setting: DrsGetSettingFn = optional_function::<DrsGetSettingFn>(
            query,
            &[NVAPI_DRS_GET_SETTING_ID, NVAPI_DRS_GET_SETTING_LEGACY_ID],
            "NvAPI_DRS_GetSetting",
        )
        .ok_or_else(|| {
            RtxHdrError::new(
                RtxHdrErrorCode::NvapiUnavailable,
                "The installed NVIDIA driver does not provide NvAPI_DRS_GetSetting.",
            )
        })?;
        let set_setting: DrsSetSettingFn = optional_function::<DrsSetSettingFn>(
            query,
            &[NVAPI_DRS_SET_SETTING_ID, NVAPI_DRS_SET_SETTING_LEGACY_ID],
            "NvAPI_DRS_SetSetting",
        )
        .ok_or_else(|| {
            RtxHdrError::new(
                RtxHdrErrorCode::NvapiUnavailable,
                "The installed NVIDIA driver does not provide NvAPI_DRS_SetSetting.",
            )
        })?;
        let delete_setting: DrsDeleteProfileSettingFn =
            optional_function::<DrsDeleteProfileSettingFn>(
                query,
                &[
                    NVAPI_DRS_DELETE_PROFILE_SETTING_ID,
                    NVAPI_DRS_DELETE_PROFILE_SETTING_LEGACY_ID,
                ],
                "NvAPI_DRS_DeleteProfileSetting",
            )
            .ok_or_else(|| {
                RtxHdrError::new(
                    RtxHdrErrorCode::NvapiUnavailable,
                    "The installed NVIDIA driver does not provide NvAPI_DRS_DeleteProfileSetting.",
                )
            })?;

        let mut session: *mut c_void = ptr::null_mut();
        // SAFETY: create_session is a valid NVAPI DRS function and `session`
        // is a writable out-pointer.
        let status = unsafe { create_session(&raw mut session) };
        if status != NVAPI_OK || session.is_null() {
            return Err(nvapi_call_failed("NvAPI_DRS_CreateSession", status));
        }
        // SAFETY: `session` is a live DRS session created above.
        let load_status = unsafe { load_settings(session) };
        if load_status != NVAPI_OK {
            // SAFETY: cleanup of the session we just created before returning.
            unsafe {
                destroy_session(session);
            }
            return Err(nvapi_call_failed("NvAPI_DRS_LoadSettings", load_status));
        }
        Ok(Self {
            _api: api,
            session,
            destroy_session,
            save_settings,
            find_application,
            find_profile,
            get_profile_info,
            enum_profiles,
            enum_applications,
            get_setting,
            set_setting,
            delete_setting,
        })
    }

    fn resolve_profile(&self, executable: &Path) -> Result<ResolvedProfile, RtxHdrError> {
        let executable_text = executable.to_str().ok_or_else(|| {
            RtxHdrError::new(
                RtxHdrErrorCode::InvalidExecutable,
                "The game executable path contains characters that are not valid Unicode.",
            )
        })?;
        let application_name = fixed_wide(executable_text).ok_or_else(|| {
            RtxHdrError::new(
                RtxHdrErrorCode::InvalidExecutable,
                "The game executable path is too long for NVAPI (2047 UTF-16 code units maximum).",
            )
        })?;

        let mut application = NvDrsApplicationV4::zeroed_with_version();
        let mut profile_handle: *mut c_void = ptr::null_mut();
        // SAFETY: session and application buffer are valid; NVAPI writes only
        // to `profile_handle` and the in/out application buffer.
        let application_status = unsafe {
            (self.find_application)(
                self.session,
                application_name.as_ptr(),
                &raw mut profile_handle,
                &raw mut application,
            )
        };

        let mut handle_found = application_status == NVAPI_OK && !profile_handle.is_null();
        if !handle_found {
            // RHI's final fallback: match the profile name against the exe name.
            let candidates: Vec<String> = [
                executable
                    .file_name()
                    .map(|value| value.to_string_lossy().into_owned()),
                executable
                    .file_stem()
                    .map(|value| value.to_string_lossy().into_owned()),
            ]
            .into_iter()
            .flatten()
            .collect();
            for candidate in candidates {
                let Some(wide_name) = fixed_wide(&candidate) else {
                    continue;
                };
                let mut candidate_handle: *mut c_void = ptr::null_mut();
                // SAFETY: session is valid and `wide_name` is a NUL-terminated
                // fixed NVAPI unicode string.
                let candidate_status = unsafe {
                    (self.find_profile)(self.session, wide_name.as_ptr(), &raw mut candidate_handle)
                };
                if candidate_status == NVAPI_OK && !candidate_handle.is_null() {
                    profile_handle = candidate_handle;
                    handle_found = true;
                    break;
                }
            }
        }
        if !handle_found {
            let detail = match application_status {
                NVAPI_EXECUTABLE_NOT_FOUND
                | NVAPI_PROFILE_NOT_FOUND
                | NVAPI_EXECUTABLE_PATH_IS_AMBIGUOUS => format!(
                    "No NVIDIA driver profile matched the game executable \"{}\" (FindApplicationByName status {application_status}; profile-name fallback also failed). Create or repair the game's profile in the NVIDIA app or NVIDIA Profile Inspector, then retry.",
                    executable.display()
                ),
                _ => format!(
                    "NVIDIA profile lookup failed for \"{}\" (FindApplicationByName status {application_status}; profile-name fallback also failed).",
                    executable.display()
                ),
            };
            return Err(RtxHdrError::new(RtxHdrErrorCode::ProfileNotFound, detail));
        }

        let mut profile_info = NvDrsProfileV1::zeroed_with_version();
        // SAFETY: valid session/profile handles and a writable profile buffer.
        let info_status =
            unsafe { (self.get_profile_info)(self.session, profile_handle, &raw mut profile_info) };
        if info_status != NVAPI_OK {
            return Err(nvapi_call_failed("NvAPI_DRS_GetProfileInfo", info_status));
        }
        let profile_name = decode_wide_string(&profile_info.profile_name);
        if profile_name.trim().is_empty() {
            return Err(RtxHdrError::new(
                RtxHdrErrorCode::NvapiCallFailed,
                "NvAPI_DRS_GetProfileInfo returned an empty profile name; the profile cannot be backed up safely.",
            ));
        }
        Ok(ResolvedProfile {
            handle: profile_handle,
            name: profile_name,
        })
    }

    /// Enumerates the executable names registered in `profile` (read-only).
    /// Used only by [`list_rtx_hdr_profiles`].
    fn profile_applications(&self, profile: *mut c_void) -> Result<Vec<String>, RtxHdrError> {
        const BATCH: u32 = 16;
        let mut names = Vec::new();
        let mut start: u32 = 0;
        loop {
            let mut batch: Vec<NvDrsApplicationV4> = (0..BATCH)
                .map(|_| NvDrsApplicationV4::zeroed_with_version())
                .collect();
            let mut count = BATCH;
            // SAFETY: live session/profile handles, `start`/`count` follow
            // NvAPI_DRS_EnumApplications, and `batch` is a writable array of
            // BATCH versioned NVDRS_APPLICATION_V4 structures.
            let status = unsafe {
                (self.enum_applications)(
                    self.session,
                    profile,
                    start,
                    &raw mut count,
                    batch.as_mut_ptr(),
                )
            };
            if status == NVAPI_END_ENUMERATION {
                break;
            }
            if status != NVAPI_OK {
                return Err(nvapi_call_failed("NvAPI_DRS_EnumApplications", status));
            }
            let got = usize::try_from(count).unwrap_or(0).min(batch.len());
            if got == 0 {
                break;
            }
            for application in &batch[..got] {
                let name = decode_wide_string(&application.app_name);
                if !name.is_empty() {
                    names.push(name);
                }
            }
            if count < BATCH {
                break;
            }
            start = start.saturating_add(BATCH);
        }
        Ok(names)
    }

    /// Reads a setting and returns `(effective, own)`. A missing setting
    /// returns `(None, None)`; an inherited value returns `(Some(v), None)`.
    fn get_setting_reading(
        &self,
        profile: *mut c_void,
        setting_id: u32,
    ) -> Result<(Option<u32>, Option<u32>), RtxHdrError> {
        let mut setting = NvDrsSettingV1::zeroed_with_version();
        let mut extra_parameter: u32 = 0;
        // SAFETY: valid session/profile handles and a writable 12320-byte
        // NVDRS_SETTING_V1 buffer plus the extra parameter required by the
        // modern GetSetting signature. The legacy 4-argument entry point
        // ignores the extra register argument under the x64 C ABI; RHI's raw
        // NVAPI code makes the same 5-argument call for both ids.
        let status = unsafe {
            (self.get_setting)(
                self.session,
                profile,
                setting_id,
                &raw mut setting,
                &raw mut extra_parameter,
            )
        };
        if status == NVAPI_SETTING_NOT_FOUND {
            return Ok((None, None));
        }
        if status != NVAPI_OK {
            return Err(nvapi_call_failed(
                &format!("NvAPI_DRS_GetSetting(0x{setting_id:08X})"),
                status,
            ));
        }
        decode_setting(&setting.raw)
    }

    /// Reads only the profile's own value (used by the enumeration helper).
    fn get_own_setting(
        &self,
        profile: *mut c_void,
        setting_id: u32,
    ) -> Result<Option<u32>, RtxHdrError> {
        self.get_setting_reading(profile, setting_id)
            .map(|(_, own)| own)
    }

    fn apply_writes(
        &self,
        profile: *mut c_void,
        writes: &[SettingWrite],
    ) -> Result<(), RtxHdrError> {
        if writes.is_empty() {
            return Ok(());
        }
        let mut touched_driver_flags = false;
        for write in writes {
            if write.setting_id == RTX_HDR_DRIVER_FLAGS_SETTING_ID {
                touched_driver_flags = true;
            }
            if let Some(value) = write.value {
                let mut setting = NvDrsSettingV1::encode_dword(write.setting_id, value);
                // SAFETY: valid DRS session/profile and a writable setting
                // structure; both trailing parameters are reserved and 0.
                let status =
                    unsafe { (self.set_setting)(self.session, profile, &raw mut setting, 0, 0) };
                if status != NVAPI_OK {
                    return Err(write_failure(
                        status,
                        &format!("Setting NVIDIA profile value 0x{:08X}", write.setting_id),
                        write.setting_id == RTX_HDR_DRIVER_FLAGS_SETTING_ID,
                    ));
                }
            } else {
                // SAFETY: valid DRS session/profile handles; setting id is
                // a plain u32.
                let status =
                    unsafe { (self.delete_setting)(self.session, profile, write.setting_id) };
                if status != NVAPI_OK && status != NVAPI_SETTING_NOT_FOUND {
                    return Err(write_failure(
                        status,
                        &format!("Deleting NVIDIA profile setting 0x{:08X}", write.setting_id),
                        write.setting_id == RTX_HDR_DRIVER_FLAGS_SETTING_ID,
                    ));
                }
            }
        }
        // One save persists the whole set; nothing is written to disk before it.
        // SAFETY: valid live DRS session.
        let save_status = unsafe { (self.save_settings)(self.session) };
        if save_status != NVAPI_OK {
            return Err(write_failure(
                save_status,
                "Saving the NVIDIA driver profile",
                touched_driver_flags,
            ));
        }
        Ok(())
    }
}

impl Drop for NvDrs {
    fn drop(&mut self) {
        // SAFETY: `session` was created by NvAPI_DRS_CreateSession and is
        // destroyed exactly once here.
        unsafe {
            (self.destroy_session)(self.session);
        }
    }
}

struct ResolvedProfile {
    handle: *mut c_void,
    name: String,
}

fn nvapi_call_failed(context: &str, status: i32) -> RtxHdrError {
    RtxHdrError::new(
        RtxHdrErrorCode::NvapiCallFailed,
        format!("{context} failed with NVAPI status {status}."),
    )
    .with_status(status)
}

/// Classifies a failed write/delete/save. The reference RHI raw NVAPI code
/// documents that writing or deleting RTX HDR driver flags (`0x00432F84`)
/// requires administrator rights; it retries through an elevated helper after
/// an in-process failure. Sobia never elevates, so it reports the structural
/// error and the raw status instead.
fn write_failure(status: i32, context: &str, driver_flags_write: bool) -> RtxHdrError {
    let privilege_denied = status == NVAPI_INVALID_USER_PRIVILEGE || status == NVAPI_ACCESS_DENIED;
    if privilege_denied || driver_flags_write {
        let reason = if privilege_denied {
            "Windows denied the NVIDIA profile change"
        } else {
            "The NVIDIA driver refused this RTX HDR driver-flags change"
        };
        RtxHdrError::new(
            RtxHdrErrorCode::ElevationRequired,
            format!(
                "{context} failed with NVAPI status {status}: {reason}. Changing or removing RTX HDR driver flags (0x00432F84) requires administrator rights. Sobia did not request elevation. If it is not running as administrator, close it, start it as administrator, and retry; the original values are still backed up."
            ),
        )
        .with_status(status)
    } else {
        RtxHdrError::new(
            RtxHdrErrorCode::WriteFailed,
            format!("{context} failed with NVAPI status {status}."),
        )
        .with_status(status)
    }
}

/// Real backend. Every method opens its own DRS session; nothing is cached
/// between calls so reads after a write come from a fresh driver snapshot.
struct NvApiBackend;

impl RtxHdrBackend for NvApiBackend {
    fn inspect(&mut self, executable: &Path) -> Result<ProfileSnapshot, RtxHdrError> {
        let drs = NvDrs::open()?;
        let profile = drs.resolve_profile(executable)?;
        let (effective_rtx_hdr_enable, rtx_hdr_enable) =
            drs.get_setting_reading(profile.handle, RTX_HDR_ENABLE_SETTING_ID)?;
        let (effective_driver_flags, driver_flags) =
            drs.get_setting_reading(profile.handle, RTX_HDR_DRIVER_FLAGS_SETTING_ID)?;
        Ok(ProfileSnapshot {
            profile_name: profile.name,
            settings: SettingsState {
                rtx_hdr_enable,
                driver_flags,
            },
            effective: SettingsState {
                rtx_hdr_enable: effective_rtx_hdr_enable,
                driver_flags: effective_driver_flags,
            },
        })
    }

    fn apply(
        &mut self,
        executable: &Path,
        expected_profile: &str,
        writes: &[SettingWrite],
    ) -> Result<(), RtxHdrError> {
        let drs = NvDrs::open()?;
        let profile = drs.resolve_profile(executable)?;
        if profile.name != expected_profile {
            return Err(RtxHdrError::new(
                RtxHdrErrorCode::ProfileMismatch,
                format!(
                    "The NVIDIA profile for \"{}\" changed from \"{expected_profile}\" to \"{}\" before the change could be saved. Nothing was written.",
                    executable.display(),
                    profile.name
                ),
            ));
        }
        drs.apply_writes(profile.handle, writes)
    }
}

// ---------------------------------------------------------------------------
// Tests: no real NVAPI is loaded or called
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT_ID: AtomicU32 = AtomicU32::new(1);

    fn temp_game() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let directory = tempfile::tempdir().expect("temp directory");
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let executable = directory.path().join(format!("game-{id}.exe"));
        fs::write(&executable, b"MZ fake executable").expect("fake executable");
        let normalized = normalize_executable(&executable).expect("normalized executable");
        let data_dir = directory.path().join("app-data");
        (directory, normalized, data_dir)
    }

    fn settings(enable: Option<u32>, flags: Option<u32>) -> SettingsState {
        SettingsState {
            rtx_hdr_enable: enable,
            driver_flags: flags,
        }
    }

    struct FakeBackend {
        executable: PathBuf,
        profile_name: String,
        /// Own values in the matched profile.
        state: SettingsState,
        /// Values inherited when the profile has no own value (base/global).
        global: SettingsState,
        calls: Vec<Vec<SettingWrite>>,
        apply_error: Option<RtxHdrError>,
        inspect_error: Option<RtxHdrError>,
        ignore_writes: bool,
    }

    impl FakeBackend {
        fn new(executable: &Path, state: SettingsState) -> Self {
            Self {
                executable: executable.to_path_buf(),
                profile_name: "Test Game".to_owned(),
                state,
                global: SettingsState::default(),
                calls: Vec::new(),
                apply_error: None,
                inspect_error: None,
                ignore_writes: false,
            }
        }

        fn effective(&self) -> SettingsState {
            SettingsState {
                rtx_hdr_enable: self.state.rtx_hdr_enable.or(self.global.rtx_hdr_enable),
                driver_flags: self.state.driver_flags.or(self.global.driver_flags),
            }
        }
    }

    impl RtxHdrBackend for FakeBackend {
        fn inspect(&mut self, executable: &Path) -> Result<ProfileSnapshot, RtxHdrError> {
            if let Some(error) = &self.inspect_error {
                return Err(error.clone());
            }
            if executable != self.executable {
                return Err(RtxHdrError::new(
                    RtxHdrErrorCode::ProfileNotFound,
                    "fake: no profile for this executable",
                ));
            }
            Ok(ProfileSnapshot {
                profile_name: self.profile_name.clone(),
                settings: self.state,
                effective: self.effective(),
            })
        }

        fn apply(
            &mut self,
            executable: &Path,
            expected_profile: &str,
            writes: &[SettingWrite],
        ) -> Result<(), RtxHdrError> {
            if executable != self.executable {
                return Err(RtxHdrError::new(
                    RtxHdrErrorCode::ProfileNotFound,
                    "fake: no profile for this executable",
                ));
            }
            if expected_profile != self.profile_name {
                return Err(RtxHdrError::new(
                    RtxHdrErrorCode::ProfileMismatch,
                    "fake: profile name changed",
                ));
            }
            self.calls.push(writes.to_vec());
            if let Some(error) = &self.apply_error {
                return Err(error.clone());
            }
            if !self.ignore_writes {
                for write in writes {
                    match write.setting_id {
                        RTX_HDR_ENABLE_SETTING_ID => self.state.rtx_hdr_enable = write.value,
                        RTX_HDR_DRIVER_FLAGS_SETTING_ID => self.state.driver_flags = write.value,
                        other => panic!("unexpected setting id {other:#X}"),
                    }
                }
            }
            Ok(())
        }
    }

    fn read_state(backup_path: &Path) -> RtxHdrBackup {
        let text = fs::read_to_string(backup_path).expect("backup file exists");
        serde_json::from_str(&text).expect("backup JSON is valid")
    }

    // ----- pure encode/decode and layout checks -----

    #[test]
    fn nvapi_layouts_match_pinned_sizes_and_versions() {
        assert_eq!(size_of::<NvDrsSettingV1>(), 12_320);
        // C sizeof values under the header's #pragma pack(push, 8): a pack cap
        // does not add trailing padding, so these are 20492 and 4116 (not
        // rounded to 8). The version word embeds sizeof, so this matters.
        assert_eq!(size_of::<NvDrsApplicationV4>(), 20_492);
        assert_eq!(size_of::<NvDrsProfileV1>(), 4_116);
        assert_eq!(
            size_of::<NvDrsApplicationV4>(),
            16_396 + NVAPI_UNICODE_STRING_MAX * 2
        );
        assert_eq!(size_of::<NvDrsProfileV1>(), 4_100 + 4 * 4);
        assert_eq!(NVDRS_SETTING_V1_SIZE, 12_320);
        assert_eq!(NVDRS_SETTING_V1_VERSION, 0x0001_3020);
        assert_eq!(NVDRS_APPLICATION_V4_VERSION, 0x0004_500C);
        assert_eq!(NVDRS_PROFILE_V1_VERSION, 0x0001_1014);
        assert_eq!(
            NVDRS_APPLICATION_V4_VERSION,
            u32::try_from(size_of::<NvDrsApplicationV4>()).expect("size fits in u32") | (4 << 16)
        );
        assert_eq!(
            NVDRS_PROFILE_V1_VERSION,
            u32::try_from(size_of::<NvDrsProfileV1>()).expect("size fits in u32") | (1 << 16)
        );
        assert_eq!(NVDRS_SETTING_ID_OFFSET, 4_100);
        assert_eq!(NVDRS_SETTING_TYPE_OFFSET, 4_104);
        assert_eq!(NVDRS_SETTING_LOCATION_OFFSET, 4_108);
        assert_eq!(NVDRS_SETTING_CURRENT_VALUE_OFFSET, 8_220);
        // Union size = 4-byte binary length + 4096-byte binary payload = 4100;
        // the currentValue union therefore starts at 4120 + 4100.
        assert_eq!(NVDRS_SETTING_CURRENT_VALUE_OFFSET, 4_120 + 4_096 + 4);
        assert_eq!(std::mem::offset_of!(NvDrsApplicationV4, flags), 16_392);
        assert_eq!(
            std::mem::offset_of!(NvDrsApplicationV4, command_line),
            16_396
        );
        assert_eq!(std::mem::offset_of!(NvDrsProfileV1, gpu_support), 4_100);
        assert_eq!(std::mem::offset_of!(NvDrsProfileV1, num_of_settings), 4_112);
        assert_eq!(std::mem::offset_of!(NvDrsApplicationV4, version), 0);
        assert_eq!(std::mem::offset_of!(NvDrsProfileV1, version), 0);
    }

    #[test]
    fn rust_nvapi_loader_uses_absolute_system32_path() {
        let path = system32_nvapi_path().expect("System32 nvapi64.dll path");
        assert_eq!(path.last().copied(), Some(0), "path must be NUL-terminated");
        let text = String::from_utf16(&path[..path.len() - 1]).expect("UTF-16 path");
        assert!(
            Path::new(&text).is_absolute(),
            "NVAPI must be loaded by absolute path: {text}"
        );
        assert!(
            text.to_ascii_lowercase()
                .ends_with("\\system32\\nvapi64.dll"),
            "NVAPI must come from System32: {text}"
        );
        assert!(
            !text.starts_with("\\\\?\\"),
            "the loader path should be a normal absolute System32 path"
        );
        assert_eq!(LOAD_LIBRARY_SEARCH_SYSTEM32, 0x0000_0800);
    }

    #[test]
    fn setting_dword_round_trips_through_rhis_offsets() {
        let encoded = NvDrsSettingV1::encode_dword(RTX_HDR_DRIVER_FLAGS_SETTING_ID, 0x06);
        assert_eq!(read_u32(&encoded.raw, 0), Some(NVDRS_SETTING_V1_VERSION));
        assert_eq!(
            read_u32(&encoded.raw, NVDRS_SETTING_ID_OFFSET),
            Some(RTX_HDR_DRIVER_FLAGS_SETTING_ID)
        );
        assert_eq!(read_u32(&encoded.raw, NVDRS_SETTING_TYPE_OFFSET), Some(0));
        assert_eq!(
            read_u32(&encoded.raw, NVDRS_SETTING_LOCATION_OFFSET),
            Some(0)
        );
        assert_eq!(
            read_u32(&encoded.raw, NVDRS_SETTING_CURRENT_VALUE_OFFSET),
            Some(0x06)
        );
        assert_eq!(
            decode_setting(&encoded.raw).expect("decode"),
            (Some(0x06), Some(0x06))
        );

        let zero = NvDrsSettingV1::encode_dword(RTX_HDR_ENABLE_SETTING_ID, 0);
        assert_eq!(
            decode_setting(&zero.raw).expect("decode"),
            (Some(0), Some(0))
        );
    }

    #[test]
    fn decode_rejects_non_dword_and_ignores_inherited_values() {
        let mut inherited = NvDrsSettingV1::encode_dword(RTX_HDR_ENABLE_SETTING_ID, 1);
        write_u32(&mut inherited.raw, NVDRS_SETTING_LOCATION_OFFSET, 2);
        assert_eq!(
            decode_setting(&inherited.raw).expect("inherited"),
            (Some(1), None)
        );

        let mut binary = NvDrsSettingV1::encode_dword(RTX_HDR_ENABLE_SETTING_ID, 1);
        write_u32(&mut binary.raw, NVDRS_SETTING_TYPE_OFFSET, 1);
        let error = decode_setting(&binary.raw).expect_err("non-DWORD must be refused");
        assert_eq!(error.code, RtxHdrErrorCode::UnsupportedSettingType);

        let error = decode_setting(&[0_u8; 100]).expect_err("short buffer");
        assert_eq!(error.code, RtxHdrErrorCode::NvapiCallFailed);
    }

    #[test]
    fn fixed_wide_and_decode_wide_string_round_trip() {
        let some = fixed_wide("C:/Games/Larp More Better/larp.exe").expect("fits");
        assert_eq!(some[0], u16::from(b'C'));
        assert_eq!(some[some.iter().position(|unit| *unit == 0).unwrap()], 0);
        assert_eq!(
            decode_wide_string(&some),
            "C:/Games/Larp More Better/larp.exe"
        );

        let max_fit = "a".repeat(NVAPI_UNICODE_STRING_MAX - 1);
        assert!(fixed_wide(&max_fit).is_some());
        let too_long = "a".repeat(NVAPI_UNICODE_STRING_MAX);
        assert!(fixed_wide(&too_long).is_none());
    }

    // ----- backup persistence -----

    #[test]
    fn fnv1a64_is_stable_and_backup_path_is_deterministic() {
        assert_eq!(fnv1a64(b"abc"), 0xe71f_a219_0541_574b);
        let (_directory, executable, data_dir) = temp_game();
        let first = backup_file_path(&executable, &data_dir).expect("backup path");
        let second = backup_file_path(&executable, &data_dir).expect("backup path");
        assert_eq!(first, second);
        assert_eq!(first.parent(), Some(data_dir.join("rtx-hdr").as_path()));
        let name = first.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("game-"));
        assert!(name.ends_with(".json"));

        // Case-insensitive path key: Windows resolves both spellings to the file.
        let differently_cased = PathBuf::from(executable.to_string_lossy().to_ascii_uppercase());
        if differently_cased.is_file() {
            assert_eq!(
                backup_file_path(&differently_cased, &data_dir).expect("backup path"),
                first
            );
        }
    }

    #[test]
    fn backup_round_trips_and_validates_ownership() {
        let (_directory, executable, data_dir) = temp_game();
        let path = backup_file_path(&executable, &data_dir).expect("backup path");
        let backup = RtxHdrBackup::from_settings(
            &executable,
            "Test Game",
            settings(Some(1), Some(0x06)),
            1_234_567,
        );
        write_backup_file(&path, &backup).expect("write backup");
        assert_eq!(
            read_backup_file(&path, &executable).expect("read backup"),
            backup
        );
        assert_eq!(
            pending_backup(&executable, &data_dir).expect("pending backup"),
            Some(backup.clone())
        );
        let json = read_state(&path);
        assert_eq!(json.schema_version, RTX_HDR_BACKUP_SCHEMA_VERSION);
        assert_eq!(json.profile_name, "Test Game");
        assert_eq!(json.rtx_hdr_enable, Some(1));
        assert_eq!(json.driver_flags, Some(0x06));

        let (_other_directory, other_executable, _) = temp_game();
        let error = read_backup_file(&path, &other_executable).expect_err("foreign backup");
        assert_eq!(error.code, RtxHdrErrorCode::BackupInvalid);

        let mut wrong_schema = backup.clone();
        wrong_schema.schema_version = 999;
        write_backup_file(&path, &wrong_schema).expect("overwrite backup");
        assert_eq!(
            read_backup_file(&path, &executable)
                .expect_err("schema")
                .code,
            RtxHdrErrorCode::BackupInvalid
        );

        fs::write(&path, b"{ not valid json").expect("corrupt backup");
        assert_eq!(
            read_backup_file(&path, &executable)
                .expect_err("corrupt")
                .code,
            RtxHdrErrorCode::BackupInvalid
        );
    }

    #[test]
    fn missing_backup_is_reported_as_backup_not_found() {
        let (_directory, executable, data_dir) = temp_game();
        let path = backup_file_path(&executable, &data_dir).expect("backup path");
        let error = read_backup_file(&path, &executable).expect_err("missing backup");
        assert_eq!(error.code, RtxHdrErrorCode::BackupNotFound);
        assert_eq!(
            pending_backup(&executable, &data_dir).expect("pending"),
            None
        );
    }

    #[test]
    fn oversized_backup_is_refused() {
        let (_directory, executable, data_dir) = temp_game();
        let path = backup_file_path(&executable, &data_dir).expect("backup path");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![b' '; 65_537]).unwrap();
        assert_eq!(
            read_backup_file(&path, &executable)
                .expect_err("oversized")
                .code,
            RtxHdrErrorCode::BackupInvalid
        );
    }

    // ----- simulated status -----

    #[test]
    fn status_reports_enabled_when_either_own_setting_is_nonzero() {
        let (_directory, executable, _) = temp_game();
        let cases = [
            (Some(1), Some(0x06), true),
            (None, Some(0x0A), true),
            (Some(1), None, true),
            (Some(2), None, true),
            (Some(0), Some(0), false),
            (Some(0), None, false),
            (None, Some(0), false),
            (None, None, false),
        ];
        for (enable, flags, expected_enabled) in cases {
            let mut backend = FakeBackend::new(&executable, settings(enable, flags));
            let status = status_with(&executable, &mut backend).expect("status");
            assert!(status.available);
            assert_eq!(
                status.enabled,
                Some(expected_enabled),
                "{enable:?} {flags:?}"
            );
            assert_eq!(status.profile_name.as_deref(), Some("Test Game"));
            assert_eq!(status.rtx_hdr_enable, enable);
            assert_eq!(status.driver_flags, flags);
            assert!(status.detail.is_some());
            assert_eq!(
                backend.calls,
                Vec::<Vec<SettingWrite>>::new(),
                "status must never write"
            );
        }
    }

    #[test]
    fn status_softens_unavailable_nvapi_and_missing_profiles() {
        let (_directory, executable, _) = temp_game();
        for code in [
            RtxHdrErrorCode::NvapiUnavailable,
            RtxHdrErrorCode::ProfileNotFound,
        ] {
            let mut backend = FakeBackend::new(&executable, settings(None, None));
            backend.inspect_error = Some(RtxHdrError::new(code, "explanation"));
            let status = status_with(&executable, &mut backend).expect("soft status");
            assert!(!status.available);
            assert_eq!(status.enabled, None);
            assert_eq!(status.detail.as_deref(), Some("explanation"));
            assert_eq!(status.profile_name, None);
        }

        let mut backend = FakeBackend::new(&executable, settings(None, None));
        backend.inspect_error = Some(RtxHdrError::new(
            RtxHdrErrorCode::UnsupportedSettingType,
            "wrong type",
        ));
        assert_eq!(
            status_with(&executable, &mut backend)
                .expect_err("hard failure")
                .code,
            RtxHdrErrorCode::UnsupportedSettingType
        );
    }

    #[test]
    fn invalid_executable_is_rejected_before_the_backend_is_called() {
        let (directory, _executable, data_dir) = temp_game();
        let missing = directory.path().join("missing.exe");
        let mut backend = FakeBackend::new(&missing, settings(Some(1), None));
        assert_eq!(
            status_with(&missing, &mut backend)
                .expect_err("missing")
                .code,
            RtxHdrErrorCode::InvalidExecutable
        );
        assert_eq!(
            disable_with(&missing, &data_dir, &mut backend)
                .expect_err("missing")
                .code,
            RtxHdrErrorCode::InvalidExecutable
        );
        assert_eq!(
            restore_with(&missing, &data_dir, &mut backend)
                .expect_err("missing")
                .code,
            RtxHdrErrorCode::InvalidExecutable
        );
        assert_eq!(backend.calls, Vec::<Vec<SettingWrite>>::new());
    }

    // ----- simulated disable / restore -----

    #[test]
    fn disable_backs_up_originals_then_zeroes_active_settings() {
        let (_directory, executable, data_dir) = temp_game();
        let mut backend = FakeBackend::new(&executable, settings(Some(1), Some(0x06)));
        let result = disable_with(&executable, &data_dir, &mut backend).expect("disable");

        assert_eq!(result.action, RtxHdrAction::Disable);
        assert!(result.changed);
        assert_eq!(result.profile_name, "Test Game");
        let backup_path = PathBuf::from(result.backup_file.expect("backup path"));
        assert_eq!(
            backup_path,
            backup_file_path(&executable, &data_dir).unwrap()
        );
        assert_eq!(backend.state, settings(Some(0), Some(0)));
        assert_eq!(
            backend.calls,
            vec![vec![
                SettingWrite {
                    setting_id: RTX_HDR_ENABLE_SETTING_ID,
                    value: Some(0),
                },
                SettingWrite {
                    setting_id: RTX_HDR_DRIVER_FLAGS_SETTING_ID,
                    value: Some(0),
                },
            ]]
        );

        let saved = read_state(&backup_path);
        assert_eq!(saved.profile_name, "Test Game");
        assert_eq!(saved.executable_path, executable.to_string_lossy());
        assert_eq!(saved.rtx_hdr_enable, Some(1));
        assert_eq!(saved.driver_flags, Some(0x06));
        assert_eq!(saved.schema_version, RTX_HDR_BACKUP_SCHEMA_VERSION);
    }

    #[test]
    fn disable_only_writes_settings_that_are_actually_active() {
        let (_directory, executable, data_dir) = temp_game();
        let mut backend = FakeBackend::new(&executable, settings(Some(1), None));
        disable_with(&executable, &data_dir, &mut backend).expect("disable enable only");
        assert_eq!(backend.state, settings(Some(0), None));
        assert_eq!(backend.calls.len(), 1);
        assert_eq!(backend.calls[0].len(), 1);
        assert_eq!(backend.calls[0][0].setting_id, RTX_HDR_ENABLE_SETTING_ID);

        let (_second_directory, other_executable, other_data_dir) = temp_game();
        let mut flags_backend = FakeBackend::new(&other_executable, settings(None, Some(0x02)));
        disable_with(&other_executable, &other_data_dir, &mut flags_backend)
            .expect("disable flags only");
        assert_eq!(flags_backend.state, settings(None, Some(0)));
        assert_eq!(flags_backend.calls.len(), 1);
        assert_eq!(flags_backend.calls[0].len(), 1);
        assert_eq!(
            flags_backend.calls[0][0].setting_id,
            RTX_HDR_DRIVER_FLAGS_SETTING_ID
        );
        let saved =
            read_state(&backup_file_path(&other_executable, &other_data_dir).expect("backup path"));
        assert_eq!(saved.rtx_hdr_enable, None);
        assert_eq!(saved.driver_flags, Some(0x02));
    }

    #[test]
    fn disable_is_a_noop_when_already_off() {
        let (_directory, executable, data_dir) = temp_game();
        for state in [
            settings(None, None),
            settings(Some(0), None),
            settings(None, Some(0)),
            settings(Some(0), Some(0)),
        ] {
            let mut backend = FakeBackend::new(&executable, state);
            let result = disable_with(&executable, &data_dir, &mut backend).expect("noop disable");
            assert!(!result.changed);
            assert_eq!(result.backup_file, None);
            assert_eq!(backend.calls, Vec::<Vec<SettingWrite>>::new());
            assert!(
                !backup_file_path(&executable, &data_dir)
                    .expect("backup path")
                    .exists()
            );
        }
    }

    #[test]
    fn disable_twice_keeps_the_first_backup_and_restore_uses_it() {
        let (_directory, executable, data_dir) = temp_game();
        let mut backend = FakeBackend::new(&executable, settings(Some(1), Some(0x06)));
        let first = disable_with(&executable, &data_dir, &mut backend).expect("first disable");
        let backup_path = PathBuf::from(first.backup_file.clone().expect("backup path"));
        let first_backup = read_state(&backup_path);

        let second = disable_with(&executable, &data_dir, &mut backend).expect("second disable");
        assert!(!second.changed);
        assert_eq!(
            second.backup_file.as_deref(),
            Some(backup_path.to_str().unwrap())
        );
        assert_eq!(
            backend.calls.len(),
            1,
            "second disable must not write again"
        );
        assert_eq!(read_state(&backup_path), first_backup);

        let restored = restore_with(&executable, &data_dir, &mut backend).expect("restore");
        assert!(restored.changed);
        assert_eq!(restored.action, RtxHdrAction::Restore);
        assert_eq!(backend.state, settings(Some(1), Some(0x06)));
        assert!(!backup_path.exists(), "restore consumes the backup");
    }

    #[test]
    fn restore_round_trips_every_original_state_shaped_value() {
        for original in [
            settings(Some(1), Some(0x06)),
            settings(None, Some(0x0A)),
            settings(Some(1), None),
            settings(Some(0), Some(0x02)),
            settings(Some(3), Some(0x23)),
        ] {
            let (_directory, executable, data_dir) = temp_game();
            let mut backend = FakeBackend::new(&executable, original);
            disable_with(&executable, &data_dir, &mut backend).expect("disable");
            let disabled_state = backend.state;
            let restored = restore_with(&executable, &data_dir, &mut backend).expect("restore");
            assert_eq!(
                backend.state, original,
                "restore must be exact for {original:?}"
            );
            assert_eq!(restored.profile_name, "Test Game");
            assert!(!backup_file_path(&executable, &data_dir).unwrap().exists());
            if disabled_state == original {
                assert!(!restored.changed);
            } else {
                assert!(restored.changed);
            }
        }
    }

    #[test]
    fn restore_deletes_settings_that_were_absent_before_disable() {
        let (_directory, executable, data_dir) = temp_game();
        let mut backend = FakeBackend::new(&executable, settings(None, Some(0x06)));
        disable_with(&executable, &data_dir, &mut backend).expect("disable");
        assert_eq!(backend.state, settings(None, Some(0)));

        // Simulate another tool having written an explicit 0 for the setting
        // that was originally absent. Restore must delete it rather than
        // leaving a new value behind.
        backend.state.rtx_hdr_enable = Some(0);
        let restored = restore_with(&executable, &data_dir, &mut backend).expect("restore");
        assert!(restored.changed);
        assert_eq!(backend.state, settings(None, Some(0x06)));
        let last_call = backend.calls.last().expect("restore applied writes");
        assert_eq!(
            last_call,
            &vec![
                SettingWrite {
                    setting_id: RTX_HDR_ENABLE_SETTING_ID,
                    value: None,
                },
                SettingWrite {
                    setting_id: RTX_HDR_DRIVER_FLAGS_SETTING_ID,
                    value: Some(0x06),
                },
            ]
        );
    }

    #[test]
    fn restore_without_a_backup_fails_without_touching_the_driver() {
        let (_directory, executable, data_dir) = temp_game();
        let mut backend = FakeBackend::new(&executable, settings(Some(1), Some(0x06)));
        let error = restore_with(&executable, &data_dir, &mut backend).expect_err("no backup");
        assert_eq!(error.code, RtxHdrErrorCode::BackupNotFound);
        assert_eq!(backend.calls, Vec::<Vec<SettingWrite>>::new());
        assert_eq!(backend.state, settings(Some(1), Some(0x06)));
    }

    #[test]
    fn restore_refuses_when_the_resolved_profile_name_changed() {
        let (_directory, executable, data_dir) = temp_game();
        let mut backend = FakeBackend::new(&executable, settings(Some(1), Some(0x06)));
        disable_with(&executable, &data_dir, &mut backend).expect("disable");
        backend.profile_name = "Renamed Game".to_owned();
        let error = restore_with(&executable, &data_dir, &mut backend).expect_err("mismatch");
        assert_eq!(error.code, RtxHdrErrorCode::ProfileMismatch);
        assert!(backup_file_path(&executable, &data_dir).unwrap().exists());
        assert_eq!(
            backend.calls.len(),
            1,
            "restore must not call apply on mismatch"
        );
    }

    #[test]
    fn elevation_required_is_structured_and_the_backup_survives_for_retry() {
        let (_directory, executable, data_dir) = temp_game();
        let backup_path = backup_file_path(&executable, &data_dir).expect("backup path");
        let elevation_error = write_failure(-137, "Saving the NVIDIA driver profile", true);
        assert_eq!(elevation_error.code, RtxHdrErrorCode::ElevationRequired);
        assert!(elevation_error.elevation_required);
        assert_eq!(elevation_error.nvapi_status, Some(-137));

        let mut backend = FakeBackend::new(&executable, settings(Some(1), Some(0x06)));
        backend.apply_error = Some(elevation_error);
        let error = disable_with(&executable, &data_dir, &mut backend).expect_err("denied");
        assert_eq!(error.code, RtxHdrErrorCode::ElevationRequired);
        assert!(error.elevation_required);
        assert_eq!(error.nvapi_status, Some(-137));
        assert!(error.message.contains(&backup_path.display().to_string()));
        assert!(backup_path.exists(), "backup must survive a failed write");
        assert_eq!(backend.state, settings(Some(1), Some(0x06)));

        // Retrying after the user restarts elevated succeeds and consumes the backup.
        backend.apply_error = None;
        let restored = restore_with(&executable, &data_dir, &mut backend).expect("restore");
        assert!(!backup_path.exists());
        assert!(
            !restored.changed,
            "failed apply never mutated the fake state"
        );
        assert_eq!(backend.state, settings(Some(1), Some(0x06)));
    }

    #[test]
    fn driver_flags_failure_is_reported_as_elevation_required() {
        let error = write_failure(-1, "Setting NVIDIA profile value 0x00432F84", true);
        assert_eq!(error.code, RtxHdrErrorCode::ElevationRequired);
        assert!(error.elevation_required);
        assert!(error.message.contains("0x00432F84"));
        assert!(error.message.contains("did not request elevation"));

        let error = write_failure(-1, "Setting NVIDIA profile value 0x00DD48FB", false);
        assert_eq!(error.code, RtxHdrErrorCode::WriteFailed);
        assert!(!error.elevation_required);
        assert!(!error.message.contains("elevation"));
    }

    #[test]
    fn verification_failure_keeps_the_backup_for_another_attempt() {
        let (_directory, executable, data_dir) = temp_game();
        let backup_path = backup_file_path(&executable, &data_dir).expect("backup path");
        let mut backend = FakeBackend::new(&executable, settings(Some(1), Some(0x06)));
        backend.ignore_writes = true;
        let error = disable_with(&executable, &data_dir, &mut backend).expect_err("not applied");
        assert_eq!(error.code, RtxHdrErrorCode::VerificationFailed);
        assert!(error.message.contains(&backup_path.display().to_string()));
        assert!(backup_path.exists());
        assert_eq!(backend.state, settings(Some(1), Some(0x06)));

        // The user clicked Disable again. The existing original-values backup
        // must be reused, not overwritten or rejected as a duplicate.
        backend.ignore_writes = false;
        let retried = disable_with(&executable, &data_dir, &mut backend).expect("retry disable");
        assert!(retried.changed);
        assert!(
            backup_path.exists(),
            "the original backup is retained for restore"
        );
        assert_eq!(backend.state, settings(Some(0), Some(0)));
        let restored = restore_with(&executable, &data_dir, &mut backend).expect("restore");
        assert!(restored.changed);
        assert_eq!(backend.state, settings(Some(1), Some(0x06)));
        assert!(!backup_path.exists());
    }

    #[test]
    fn inherited_global_rtx_hdr_is_reported_then_overridden_and_restored() {
        let (_directory, executable, data_dir) = temp_game();
        let mut backend = FakeBackend::new(&executable, settings(None, None));
        backend.global = settings(Some(1), None);

        let status = status_with(&executable, &mut backend).expect("status");
        assert!(status.available);
        assert_eq!(status.enabled, Some(true));
        assert_eq!(status.rtx_hdr_enable, None);
        assert_eq!(status.effective_rtx_hdr_enable, Some(1));
        assert_eq!(status.driver_flags, None);
        assert_eq!(status.effective_driver_flags, None);
        assert!(
            status
                .detail
                .as_deref()
                .unwrap_or_default()
                .contains("inherited")
        );

        let result =
            disable_with(&executable, &data_dir, &mut backend).expect("disable inherited RTX HDR");
        assert!(result.changed);
        assert_eq!(backend.state, settings(Some(0), None));
        assert_eq!(
            backend.calls[0],
            vec![SettingWrite {
                setting_id: RTX_HDR_ENABLE_SETTING_ID,
                value: Some(0),
            }]
        );
        let backup_path = backup_file_path(&executable, &data_dir).expect("backup path");
        let backup = read_state(&backup_path);
        assert_eq!(
            backup.rtx_hdr_enable, None,
            "the backup must record the original OWN state, not the inherited value"
        );
        assert_eq!(backup.driver_flags, None);

        let off_status = status_with(&executable, &mut backend).expect("status");
        assert_eq!(off_status.enabled, Some(false));
        assert_eq!(off_status.rtx_hdr_enable, Some(0));
        assert_eq!(off_status.effective_rtx_hdr_enable, Some(0));

        let restored = restore_with(&executable, &data_dir, &mut backend).expect("restore");
        assert!(restored.changed);
        assert_eq!(backend.state, settings(None, None));
        assert!(!backup_path.exists());
        let restored_status = status_with(&executable, &mut backend).expect("status");
        assert_eq!(
            restored_status.enabled,
            Some(true),
            "restoring must return to the inherited global RTX HDR state"
        );
        assert_eq!(restored_status.rtx_hdr_enable, None);
        assert_eq!(restored_status.effective_rtx_hdr_enable, Some(1));
    }

    #[test]
    fn serialized_shapes_are_stable_for_the_frontend() {
        let status = RtxHdrStatus {
            available: true,
            enabled: Some(true),
            detail: Some("detail".to_owned()),
            profile_name: Some("Test Game".to_owned()),
            rtx_hdr_enable: Some(1),
            driver_flags: Some(0x06),
            effective_rtx_hdr_enable: Some(1),
            effective_driver_flags: Some(0x06),
        };
        let value = serde_json::to_value(&status).expect("serialize status");
        assert_eq!(value["available"], true);
        assert_eq!(value["enabled"], true);
        assert_eq!(value["profileName"], "Test Game");
        assert_eq!(value["rtxHdrEnable"], 1);
        assert_eq!(value["driverFlags"], 6);
        assert_eq!(value["effectiveRtxHdrEnable"], 1);
        assert_eq!(value["effectiveDriverFlags"], 6);

        let error =
            RtxHdrError::new(RtxHdrErrorCode::ElevationRequired, "admin needed").with_status(-1);
        let value = serde_json::to_value(&error).expect("serialize error");
        assert_eq!(value["code"], "elevationRequired");
        assert_eq!(value["elevationRequired"], true);
        assert_eq!(value["nvapiStatus"], -1);

        let result = RtxHdrResult {
            action: RtxHdrAction::Disable,
            changed: true,
            profile_name: "Test Game".to_owned(),
            backup_file: Some("C:/state.json".to_owned()),
            detail: "disabled".to_owned(),
        };
        let value = serde_json::to_value(&result).expect("serialize result");
        assert_eq!(value["action"], "disable");
        assert_eq!(value["backupFile"], "C:/state.json");
        assert_eq!(value["profileName"], "Test Game");
    }

    // ----- elevated helper script text (built, never executed here) -----

    #[test]
    fn base64_encoding_matches_reference_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64_encode("é".as_bytes()), "w6k=");
    }

    #[test]
    fn elevated_script_pins_ids_offsets_and_base64_encodes_the_profile_name() {
        let enable_id = RTX_HDR_ENABLE_SETTING_ID;
        let flags_id = RTX_HDR_DRIVER_FLAGS_SETTING_ID;
        let profile = "Larp's \"Profile\"";
        let script =
            elevated_write_script(profile, &[(flags_id, 0), (enable_id, 0)]).expect("script");
        let expected_b64 = base64_encode(profile.as_bytes());
        assert!(script.contains(&format!("$profileNameB64 = '{expected_b64}'")));
        assert!(
            !script.contains(profile),
            "the profile name must never be interpolated into script source"
        );
        assert!(
            script.is_ascii(),
            "the generated script must stay pure ASCII"
        );
        assert!(script.contains("Convert.FromBase64String(profileNameBase64)"));
        assert!(script.contains("private const uint LOAD_LIBRARY_SEARCH_SYSTEM32 = 0x00000800u;"));
        assert!(script.contains("Environment.SystemDirectory"));
        assert!(
            script.contains(
                "string dllPath = System.IO.Path.Combine(systemDirectory, \"nvapi64.dll\")"
            )
        );
        assert!(
            script.contains("LoadLibraryExW(dllPath, IntPtr.Zero, LOAD_LIBRARY_SEARCH_SYSTEM32)")
        );
        assert!(script.contains("GetProcAddress(nvapiModule, \"nvapi_QueryInterface\")"));
        assert!(
            !script.contains("DllImport(\"nvapi64.dll\""),
            "the helper must never DllImport nvapi64.dll by bare name (DLL planting)"
        );
        assert!(script.contains("0x8A2CF5F5u"));
        assert!(script.contains("0x577DD202u"));
        assert!(script.contains("0x0694D52E"));
        assert!(script.contains("0x375DBD6B"));
        assert!(script.contains("0xFCBC7E14"));
        assert!(script.contains("0xDAD9CFF8"));
        assert!(script.contains("0x7E4A9A0B"));
        assert!(script.contains("0xD20D29DFu"));
        assert!(script.contains("0xE4A26362u"));
        assert!(script.contains("const int size = 12320;"));
        assert!(script.contains("Marshal.WriteInt32(memory, 0, size | (1 << 16));"));
        assert!(script.contains("Marshal.WriteInt32(memory, 4100, unchecked((int)id));"));
        assert!(script.contains("Marshal.WriteInt32(memory, 4104, 0);"));
        assert!(script.contains("Marshal.WriteInt32(memory, 8220, unchecked((int)value));"));
        assert!(script.contains(&format!(
            "[uint32[]]$ids = @([uint32]{flags_id}, [uint32]{enable_id})"
        )));
        assert!(script.contains("[uint32[]]$values = @([uint32]0, [uint32]0)"));
        assert!(script.contains("[uint32[]]$deleteIds = @()"));
        assert!(!script.contains("__SOBIA_"));
        assert!(script.contains("exit $code"));
        assert!(
            !script.contains("Start-Process"),
            "the script must not elevate or spawn anything itself"
        );
        assert!(!script.contains("Start-Process -Verb RunAs"));
    }

    #[test]
    fn elevated_script_never_interpolates_smart_quotes_or_apostrophes() {
        for profile in [
            "Larp\u{2019}s \u{201C}Profile\u{201D}",
            "O\u{2018}Brien\u{2019}s Game",
            "Test'Game\"And\u{201D}More",
        ] {
            let script =
                elevated_write_script(profile, &[(RTX_HDR_ENABLE_SETTING_ID, 0)]).expect("script");
            let expected_b64 = base64_encode(profile.as_bytes());
            assert!(script.contains(&format!("$profileNameB64 = '{expected_b64}'")));
            assert!(!script.contains(profile));
            assert!(script.is_ascii());
            for smart_quote in ['\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}'] {
                assert!(
                    !script.contains(smart_quote),
                    "smart quote {smart_quote:?} must not appear in script source"
                );
            }
        }
    }

    #[test]
    fn elevated_script_refuses_unknown_ids_and_unusable_profile_names() {
        assert!(elevated_write_script("Test Game", &[(0x1234_5678, 0)]).is_err());
        assert!(elevated_write_script("", &[]).is_err());
        assert!(elevated_write_script("Test\nGame", &[]).is_err());
        let too_long = "a".repeat(NVAPI_UNICODE_STRING_MAX);
        assert!(elevated_write_script(&too_long, &[]).is_err());
        assert!(build_elevated_script("Test Game", &[], &[0x1234_5678]).is_err());
    }

    #[test]
    fn elevated_disable_script_recomputes_effective_writes() {
        let enable_id = RTX_HDR_ENABLE_SETTING_ID;
        let flags_id = RTX_HDR_DRIVER_FLAGS_SETTING_ID;
        let (_directory, executable, data_dir) = temp_game();
        let path = backup_file_path(&executable, &data_dir).expect("backup path");
        let name_b64 = base64_encode(b"Test Game");

        // Both own values active.
        write_backup_file(
            &path,
            &RtxHdrBackup::from_settings(
                &executable,
                "Test Game",
                settings(Some(1), Some(0x06)),
                1,
            ),
        )
        .expect("write backup");
        let mut backend = FakeBackend::new(&executable, settings(Some(1), Some(0x06)));
        let script = elevated_disable_script_with(&executable, &data_dir, &mut backend)
            .expect("build elevated disable script");
        assert!(script.contains(&format!("$profileNameB64 = '{name_b64}'")));
        assert!(script.contains(&format!(
            "[uint32[]]$ids = @([uint32]{enable_id}, [uint32]{flags_id})"
        )));
        assert!(script.contains("[uint32[]]$values = @([uint32]0, [uint32]0)"));
        assert!(script.contains("[uint32[]]$deleteIds = @()"));

        // Only RTX_HDR_ENABLE is set; the absent flags id must not be written.
        write_backup_file(
            &path,
            &RtxHdrBackup::from_settings(&executable, "Test Game", settings(Some(1), None), 2),
        )
        .expect("write backup");
        let mut backend = FakeBackend::new(&executable, settings(Some(1), None));
        let script = elevated_disable_script_with(&executable, &data_dir, &mut backend)
            .expect("build elevated disable script");
        assert!(script.contains(&format!("[uint32[]]$ids = @([uint32]{enable_id})")));
        assert!(script.contains("[uint32[]]$values = @([uint32]0)"));
        assert!(
            !script.contains(&format!("[uint32]{flags_id}")),
            "a setting that is clean must not be written by the disable helper"
        );

        // Inherited global enable: the backup records own=None, but effective
        // enable=1, so disable still has to add an own 0 override.
        write_backup_file(
            &path,
            &RtxHdrBackup::from_settings(&executable, "Test Game", settings(None, None), 3),
        )
        .expect("write backup");
        let mut backend = FakeBackend::new(&executable, settings(None, None));
        backend.global = settings(Some(1), None);
        let script = elevated_disable_script_with(&executable, &data_dir, &mut backend)
            .expect("build elevated disable script");
        assert!(script.contains(&format!("[uint32[]]$ids = @([uint32]{enable_id})")));
        assert!(script.contains("[uint32[]]$values = @([uint32]0)"));
        assert!(script.contains("[uint32[]]$deleteIds = @()"));

        fs::remove_file(&path).expect("remove backup");
        let mut backend = FakeBackend::new(&executable, settings(Some(1), None));
        assert_eq!(
            elevated_disable_script_with(&executable, &data_dir, &mut backend)
                .expect_err("no backup")
                .code,
            RtxHdrErrorCode::BackupNotFound
        );
    }

    #[test]
    fn elevated_restore_script_sets_originals_and_deletes_absent_original_overrides() {
        let enable_id = RTX_HDR_ENABLE_SETTING_ID;
        let flags_id = RTX_HDR_DRIVER_FLAGS_SETTING_ID;
        let (_directory, executable, data_dir) = temp_game();
        let path = backup_file_path(&executable, &data_dir).expect("backup path");

        // Originals were present: restore sets both back to their original DWORDs.
        write_backup_file(
            &path,
            &RtxHdrBackup::from_settings(
                &executable,
                "Test Game",
                settings(Some(1), Some(0x06)),
                1,
            ),
        )
        .expect("write backup");
        let mut backend = FakeBackend::new(&executable, settings(Some(0), Some(0)));
        let script = elevated_restore_script_with(&executable, &data_dir, &mut backend)
            .expect("build elevated restore script");
        assert!(script.contains(&format!(
            "[uint32[]]$ids = @([uint32]{enable_id}, [uint32]{flags_id})"
        )));
        assert!(script.contains("[uint32[]]$values = @([uint32]1, [uint32]6)"));
        assert!(script.contains("[uint32[]]$deleteIds = @()"));
        assert!(script.contains("DrsDeleteProfileSetting"));
        assert!(script.contains("0xD20D29DFu"));
        assert!(script.contains("0xE4A26362u"));

        // Originals were absent: restore must delete the per-game 0 override.
        write_backup_file(
            &path,
            &RtxHdrBackup::from_settings(&executable, "Test Game", settings(None, None), 2),
        )
        .expect("write backup");
        let mut backend = FakeBackend::new(&executable, settings(Some(0), None));
        let script = elevated_restore_script_with(&executable, &data_dir, &mut backend)
            .expect("build elevated restore script");
        assert!(script.contains("[uint32[]]$ids = @()"));
        assert!(script.contains("[uint32[]]$values = @()"));
        assert!(script.contains(&format!("[uint32[]]$deleteIds = @([uint32]{enable_id})")));

        backend.profile_name = "Other Game".to_owned();
        assert_eq!(
            elevated_restore_script_with(&executable, &data_dir, &mut backend)
                .expect_err("profile mismatch")
                .code,
            RtxHdrErrorCode::ProfileMismatch
        );
    }
}
