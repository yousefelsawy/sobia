use std::io;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SobiaError {
    #[error("This folder does not look like a prepared Larp More Better installation: {reason}")]
    NotAnLmbInstall { reason: String },

    #[error(
        "LMB's settings file could not be found at {path}. Start LMB once so it can create the file."
    )]
    ConfigMissing { path: PathBuf },

    #[error("LMB's settings file is larger than Sobia's {limit} byte safety limit.")]
    ConfigTooLarge { limit: u64 },

    #[error("LMB's settings file is not valid UTF-8 text.")]
    ConfigNotUtf8,

    #[error("Sobia could not read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("Sobia could not write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("Sobia cannot safely edit this document: {reason}")]
    DocumentNotEditable { reason: String },

    #[error("LMB settings are read-only in Sobia right now: {reason}")]
    ReadOnly { reason: String },

    #[error(
        "Another LMB launch, save, or settings change is in progress. Try again when it finishes."
    )]
    Locked,

    #[error("lmb.toml changed after Sobia loaded it. Reload the settings before trying again.")]
    StaleRevision { expected: String, actual: String },

    #[error("No changes were supplied.")]
    NoChanges,

    #[error("Sobia does not know a writable setting named '{setting}'.")]
    UnknownSetting { setting: String },

    #[error("Sobia could not find an LMB profile named '{profile}'.")]
    ProfileNotFound { profile: String },

    #[error("This is not a usable LMB profile: {reason}")]
    InvalidProfile { reason: String },

    #[error("The value for '{setting}' is not valid: {message}")]
    InvalidValue { setting: String, message: String },

    #[error("The same setting was changed more than once in one request: '{setting}'.")]
    DuplicateChange { setting: String },

    #[error(
        "Sobia could not safely replace lmb.toml ({reason}). The original file is still in place."
    )]
    AtomicReplaceFailed { reason: String },

    #[error(
        "The edited settings could not be read back correctly ({reason}). Sobia restored the previous file."
    )]
    WriteVerificationFailed { reason: String },

    #[error("The official LMB launcher was not found at {path}.")]
    LauncherMissing { path: PathBuf },

    #[error("The LMB installation is not ready to launch: {reason}")]
    LaunchUnavailable { reason: String },
}

impl SobiaError {
    /// Stable, coarse code used by the desktop boundary and tests.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotAnLmbInstall { .. } => "notAnLmbInstall",
            Self::ConfigMissing { .. } => "configMissing",
            Self::ConfigTooLarge { .. } => "configTooLarge",
            Self::ConfigNotUtf8 => "configNotUtf8",
            Self::Read { .. } => "readFailed",
            Self::Write { .. } => "writeFailed",
            Self::DocumentNotEditable { .. } => "documentNotEditable",
            Self::ReadOnly { .. } => "readOnly",
            Self::Locked => "locked",
            Self::StaleRevision { .. } => "staleRevision",
            Self::NoChanges => "noChanges",
            Self::UnknownSetting { .. } => "unknownSetting",
            Self::ProfileNotFound { .. } => "profileNotFound",
            Self::InvalidProfile { .. } => "invalidProfile",
            Self::InvalidValue { .. } => "invalidValue",
            Self::DuplicateChange { .. } => "duplicateChange",
            Self::AtomicReplaceFailed { .. } => "atomicReplaceFailed",
            Self::WriteVerificationFailed { .. } => "writeVerificationFailed",
            Self::LauncherMissing { .. } => "launcherMissing",
            Self::LaunchUnavailable { .. } => "launchUnavailable",
        }
    }
}
