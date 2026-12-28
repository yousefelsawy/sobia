//! Signed update checks and downloads for Sobia.
//!
//! This module is deliberately self-contained: it never reads or writes a Larp
//! More Better (LMB) installation, and it does not change LMB compatibility
//! policy. `sobia_lmb::inspect_install` remains the only source of truth for
//! whether an LMB installation may be edited. Updating Sobia alone must leave an
//! old or unknown LMB installation on that existing read-only path.
//!
//! # Trust model
//!
//! * `https://api.github.com/repos/yousefelsawy/sobia/releases/latest` is only
//!   used to discover the newest public release and its asset list.
//! * The release must contain a `latest.json` asset. It carries the version,
//!   tag, target, installer asset name, byte size, SHA-256, and an Ed25519
//!   signature over the canonical payload described below.
//! * The signing public key is compiled into Sobia as
//!   [`RELEASE_PUBLIC_KEY_HEX`]. A missing key, a missing release (GitHub answers
//!   404 while the repository is private), or an invalid signature fails closed.
//! * SHA-256 is only an integrity cross-check of the downloaded bytes against
//!   the signed values. It is never the trust anchor.
//! * [`download_and_verify`] only stages and verifies a file. Installing is a
//!   separate, explicit action ([`launch_staged_installer`]); nothing here runs
//!   automatically, and no function accepts an LMB path.
//!
//! # Canonical payload
//!
//! The Ed25519 signature in `latest.json` covers the UTF-8 bytes of the
//! following LF-terminated text. There is no BOM, no CR, no space around `=`,
//! and a trailing newline:
//!
//! ```text
//! sobia-update-manifest-v1
//! version=0.2.0
//! tag=v0.2.0
//! target=windows-x86_64
//! asset=Sobia_0.2.0_x64-setup.exe
//! sha256=<64 lowercase hex characters>
//! size=123456789
//! ```
//!
//! Field rules: `version` is exactly `MAJOR.MINOR.PATCH` (decimal, no leading
//! zeroes, no pre-release suffix), `tag` is `v` + `version`, `target` is
//! `windows-x86_64`, `asset` is a plain ASCII `.exe` file name with no path
//! separators, `sha256` is 64 lowercase hex characters, `size` is the exact
//! positive byte length (at most 512 MiB), and `signature` is the 128-character
//! lowercase hex Ed25519 signature of the payload above. The latest release's
//! GitHub tag must be `v` + `version`, and the release must list the installer
//! asset with exactly the signed size.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ed25519_dalek::{Signature, VerifyingKey};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// GitHub repository that will host Sobia's public releases.
#[allow(dead_code)]
pub const RELEASES_REPOSITORY: &str = "yousefelsawy/sobia";

/// Hex-encoded 32-byte Ed25519 public key used to verify `latest.json`.
///
/// Leave this empty until the release signing key exists: an empty value makes
/// [`check_latest`] return [`UpdateStatus::Unavailable`] without touching the
/// network. Fill it with the **public** half only (64 lowercase hex characters);
/// the private key must never be stored in this repository or in the app.
pub const RELEASE_PUBLIC_KEY_HEX: &str =
    "d8930014fe8da050645aad61cf90d81d08ab056ce298642a8eef4107720207db";

/// Target identifier used in `latest.json` and in the GitHub asset list.
pub const UPDATE_TARGET: &str = "windows-x86_64";

const RELEASES_API_LATEST_URL: &str =
    "https://api.github.com/repos/yousefelsawy/sobia/releases/latest";
const RELEASES_DOWNLOAD_BASE: &str = "https://github.com/yousefelsawy/sobia/releases/download";
#[allow(dead_code)]
const RELEASE_PAGE_BASE: &str = "https://github.com/yousefelsawy/sobia/releases/tag";

const MANIFEST_SCHEMA: u32 = 1;
const MANIFEST_ASSET_NAME: &str = "latest.json";

const MAX_RELEASE_JSON_BYTES: u64 = 512 * 1024;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_UPDATE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ASSET_NAME_LEN: usize = 128;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const METADATA_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const MAX_REDIRECTS: usize = 5;

const GITHUB_API_ACCEPT: &str = "application/vnd.github+json";
const OCTET_STREAM_ACCEPT: &str = "application/octet-stream";
const USER_AGENT: &str = concat!("sobia-updater/", env!("CARGO_PKG_VERSION"));

const WHAT_RELEASE_CHECK: &str = "GitHub release check";
const WHAT_MANIFEST: &str = "release manifest request";
const WHAT_DOWNLOAD: &str = "update download";

/// A verified `latest.json` manifest.
///
/// These fields are serialized in camelCase and may be sent to the frontend and
/// passed back to [`download_and_verify`] or [`launch_staged_installer`]; both
/// re-verify the signature and every field before trusting them again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCandidate {
    /// Normalized version, e.g. `0.2.0`.
    pub version: String,
    /// Release tag, always `v` + `version`.
    pub tag: String,
    /// Target identifier, always [`UPDATE_TARGET`].
    pub target: String,
    /// Plain file name of the installer asset, e.g. `Sobia_0.2.0_x64-setup.exe`.
    pub asset: String,
    /// Lowercase hex SHA-256 of the installer asset.
    pub sha256: String,
    /// Exact byte length of the installer asset.
    pub size: u64,
    /// Lowercase hex Ed25519 signature over the canonical payload.
    pub signature: String,
}

impl UpdateCandidate {
    /// Web page for this release, for an explicit "View release" action.
    #[must_use]
    #[allow(dead_code)]
    pub fn release_url(&self) -> String {
        format!("{RELEASE_PAGE_BASE}/{}", self.tag)
    }
}

/// Reason a check could not offer an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateUnavailableCode {
    /// This build has no [`RELEASE_PUBLIC_KEY_HEX`] yet.
    SigningKeyNotConfigured,
    /// GitHub answered 404: the repository may be private, or there may be no
    /// published public release yet.
    NoPublicRelease,
    /// Automatic updates only exist for [`UPDATE_TARGET`].
    UnsupportedPlatform,
}

/// Human-readable explanation attached to [`UpdateStatus::Unavailable`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUnavailable {
    pub code: UpdateUnavailableCode,
    pub message: String,
}

impl UpdateUnavailable {
    fn signing_key_not_configured() -> Self {
        Self {
            code: UpdateUnavailableCode::SigningKeyNotConfigured,
            message: "This build of Sobia has no release signing key configured, so updates \
                      cannot be verified yet."
                .to_owned(),
        }
    }

    fn no_public_release() -> Self {
        Self {
            code: UpdateUnavailableCode::NoPublicRelease,
            message: "No public Sobia release was found. The repository may still be private, or \
                      no release has been published yet."
                .to_owned(),
        }
    }

    fn unsupported_platform() -> Self {
        Self {
            code: UpdateUnavailableCode::UnsupportedPlatform,
            message: format!("Automatic updates are only available for {UPDATE_TARGET} builds."),
        }
    }
}

/// Result of checking GitHub for a newer Sobia release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UpdateStatus {
    /// Checking is not possible (no key, no public release yet, other platform).
    Unavailable { reason: UpdateUnavailable },
    /// The newest published release is not newer than this build.
    UpToDate {
        current_version: String,
        latest_version: String,
    },
    /// A signed, newer release is available for download.
    Available {
        current_version: String,
        candidate: UpdateCandidate,
    },
}

/// A downloaded installer that passed size, SHA-256, and signature checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedUpdate {
    pub candidate: UpdateCandidate,
    /// Fully verified staged installer path inside the staging directory.
    pub path: PathBuf,
    /// Number of bytes verified on disk.
    pub bytes: u64,
}

/// Structured failure from an update check, download, or launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// No release signing key has been embedded in this build.
    SigningKeyNotConfigured,
    /// The embedded signing key is not 32 bytes of lowercase hex / a valid point.
    InvalidSigningKey(String),
    /// Updates do not exist for this platform.
    UnsupportedPlatform,
    /// An HTTP request did not complete (DNS, TLS, timeout, connection reset).
    Network { what: &'static str, message: String },
    /// A server answered with an unexpected HTTP status.
    Http { what: &'static str, status: u16 },
    /// A response was larger than this updater is willing to read.
    ResponseTooLarge { what: &'static str, limit: u64 },
    /// GitHub's release data is unusable or inconsistent with the manifest.
    InvalidRelease(String),
    /// `latest.json` is malformed or violates a field rule.
    InvalidManifest(String),
    /// A version string is not strict `MAJOR.MINOR.PATCH`.
    InvalidVersion(String),
    /// The Ed25519 signature over the canonical payload did not verify.
    SignatureInvalid,
    /// The signed manifest is for another platform target.
    WrongTarget {
        expected: &'static str,
        found: String,
    },
    /// The manifest disagrees with the GitHub release's tag or asset list.
    ReleaseAssetMismatch(String),
    /// The downloaded byte count differs from the signed manifest.
    SizeMismatch { expected: u64, actual: u64 },
    /// The downloaded content differs from the signed SHA-256.
    HashMismatch { expected: String, actual: String },
    /// A staged file could not be created, read, replaced, or flushed.
    Io {
        action: &'static str,
        path: String,
        message: String,
    },
    /// The verified installer could not be started.
    InstallerLaunch { path: String, message: String },
}

impl UpdateError {
    /// Stable machine-readable code for a `CommandError` or UI message.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::SigningKeyNotConfigured => "signingKeyNotConfigured",
            Self::InvalidSigningKey(_) => "invalidSigningKey",
            Self::UnsupportedPlatform => "unsupportedPlatform",
            Self::Network { .. } => "networkError",
            Self::Http { .. } => "httpError",
            Self::ResponseTooLarge { .. } => "responseTooLarge",
            Self::InvalidRelease(_) => "invalidRelease",
            Self::InvalidManifest(_) => "invalidManifest",
            Self::InvalidVersion(_) => "invalidVersion",
            Self::SignatureInvalid => "signatureInvalid",
            Self::WrongTarget { .. } => "wrongTarget",
            Self::ReleaseAssetMismatch(_) => "releaseAssetMismatch",
            Self::SizeMismatch { .. } => "sizeMismatch",
            Self::HashMismatch { .. } => "hashMismatch",
            Self::Io { .. } => "updateIoError",
            Self::InstallerLaunch { .. } => "installerLaunchFailed",
        }
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SigningKeyNotConfigured => {
                formatter.write_str("This build of Sobia has no release signing key configured.")
            }
            Self::InvalidSigningKey(message) => {
                write!(
                    formatter,
                    "The embedded Sobia update signing key is invalid: {message}"
                )
            }
            Self::UnsupportedPlatform => {
                write!(
                    formatter,
                    "Sobia updates are only available for {UPDATE_TARGET} builds."
                )
            }
            Self::Network { what, message } => {
                write!(formatter, "Could not complete the {what}: {message}")
            }
            Self::Http { what, status } => {
                write!(formatter, "The {what} failed with HTTP {status}.")
            }
            Self::ResponseTooLarge { what, limit } => {
                write!(
                    formatter,
                    "The {what} was larger than the {limit}-byte limit."
                )
            }
            Self::InvalidRelease(message) => {
                write!(
                    formatter,
                    "GitHub returned an unusable Sobia release: {message}"
                )
            }
            Self::InvalidManifest(message) => {
                write!(formatter, "The Sobia update manifest is invalid: {message}")
            }
            Self::InvalidVersion(value) => {
                write!(
                    formatter,
                    "{value:?} is not a strict MAJOR.MINOR.PATCH version."
                )
            }
            Self::SignatureInvalid => {
                formatter.write_str("The Sobia update manifest signature could not be verified.")
            }
            Self::WrongTarget { expected, found } => {
                write!(
                    formatter,
                    "That update is for {found}, not this {expected} build."
                )
            }
            Self::ReleaseAssetMismatch(message) => {
                write!(
                    formatter,
                    "The signed update does not match the GitHub release: {message}"
                )
            }
            Self::SizeMismatch { expected, actual } => {
                write!(
                    formatter,
                    "The downloaded update is {actual} bytes; the signed manifest expects {expected}."
                )
            }
            Self::HashMismatch { expected, actual } => {
                write!(
                    formatter,
                    "The downloaded update has SHA-256 {actual}; the signed manifest expects {expected}."
                )
            }
            Self::Io {
                action,
                path,
                message,
            } => write!(formatter, "Could not {action} at {path}: {message}"),
            Self::InstallerLaunch { path, message } => {
                write!(
                    formatter,
                    "Could not start the downloaded Sobia installer at {path}: {message}"
                )
            }
        }
    }
}

impl std::error::Error for UpdateError {}

/// Check GitHub for a newer Sobia release.
///
/// Returns `Ok(UpdateStatus::Unavailable)` when the build has no signing key,
/// the platform is unsupported, or GitHub says there is no public release
/// (HTTP 404 is the normal answer while the repository is private). Network and
/// protocol failures are `Err(UpdateError)`. No file is written.
pub async fn check_latest() -> Result<UpdateStatus, UpdateError> {
    let Some(public_key) = configured_public_key()? else {
        return Ok(UpdateStatus::Unavailable {
            reason: UpdateUnavailable::signing_key_not_configured(),
        });
    };
    if !platform_is_supported() {
        return Ok(UpdateStatus::Unavailable {
            reason: UpdateUnavailable::unsupported_platform(),
        });
    }
    let current = Version::parse(env!("CARGO_PKG_VERSION"))
        .map_err(|_| UpdateError::InvalidVersion(env!("CARGO_PKG_VERSION").to_owned()))?;
    let client = http_client(true)?;
    check_latest_with(
        &client,
        RELEASES_API_LATEST_URL,
        RELEASES_DOWNLOAD_BASE,
        current,
        &public_key,
    )
    .await
}

/// Download the candidate's installer into `staging_dir` and verify it again.
///
/// The candidate signature, asset name, target, and size rules are checked
/// before any network request or file write. The file is then streamed into
/// `<staging_dir>/sobia-<version>/<asset>` only after its exact signed length
/// and SHA-256 match; failures remove the partial file. Repeating the call is
/// safe: an already verified staged file is reused.
///
/// `staging_dir` should be an app-owned directory computed in Rust (for example
/// `app_local_data_dir()/updates`), never a path supplied by the webview. This
/// function never touches an LMB installation.
pub async fn download_and_verify(
    candidate: &UpdateCandidate,
    staging_dir: &Path,
) -> Result<StagedUpdate, UpdateError> {
    if !platform_is_supported() {
        return Err(UpdateError::UnsupportedPlatform);
    }
    let public_key = require_public_key()?;
    let candidate_version = Version::parse(&candidate.version)?;
    ensure_newer_than_installed(candidate_version)?;
    let client = http_client(true)?;
    download_and_verify_with(
        &client,
        RELEASES_DOWNLOAD_BASE,
        candidate,
        staging_dir,
        &public_key,
    )
    .await
}

/// Start the previously staged Sobia installer, only after an explicit user act.
///
/// This is intentionally separate from [`download_and_verify`]. The embedded
/// key and the candidate signature are verified again, the staged file is
/// re-hashed, and only a plain `.exe` inside
/// `<staging_dir>/sobia-<version>/` can be started. It is spawned without
/// arguments (the normal interactive installer), not silently. Callers must
/// wire it only to an explicit "Install Sobia update" confirmation and never
/// pass an LMB path. Sobia's installer may close or replace Sobia itself; it
/// must not be expected to touch, update, or migrate LMB.
pub fn launch_staged_installer(
    candidate: &UpdateCandidate,
    staging_dir: &Path,
) -> Result<(), UpdateError> {
    let public_key = require_public_key()?;
    let version = verify_candidate(candidate, &public_key)?;
    ensure_newer_than_installed(version)?;
    let path = staging_dir
        .join(format!("sobia-{}", version.text()))
        .join(&candidate.asset);
    verify_staged_file(candidate, &path)?;
    #[cfg(windows)]
    if process_is_elevated() {
        return Err(UpdateError::InstallerLaunch {
            path: path.display().to_string(),
            message: "Sobia is running with administrator rights. For your safety an update installer is never started from an elevated launcher. Close Sobia, start it normally, and try again; LMB is untouched.".to_owned(),
        });
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    Command::new(&path)
        .current_dir(parent)
        .spawn()
        .map_err(|error| UpdateError::InstallerLaunch {
            path: path.display().to_string(),
            message: error.to_string(),
        })?;
    Ok(())
}

/// True when the current token can perform administrator actions. The updater
/// refuses to launch a user-writable staged installer from such a process, so a
/// same-user process cannot swap the verified executable before `CreateProcess`
/// and inherit Sobia's elevated token. Any query failure fails closed.
#[cfg(windows)]
fn process_is_elevated() -> bool {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(
            process_handle: *mut c_void,
            desired_access: u32,
            token_handle: *mut *mut c_void,
        ) -> i32;
        fn GetTokenInformation(
            token_handle: *mut c_void,
            information_class: u32,
            information: *mut c_void,
            information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    let mut token = std::ptr::null_mut();
    // SAFETY: valid pseudo-handle, TOKEN_QUERY access, and an out pointer.
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), 0x0008, &raw mut token) };
    if opened == 0 {
        return true;
    }
    let mut elevated: u32 = 1;
    let mut returned = 0_u32;
    // TokenElevation = 20; it is a DWORD. SAFETY: buffers have the stated size.
    let read = unsafe {
        GetTokenInformation(
            token,
            20,
            (&raw mut elevated).cast::<c_void>(),
            4,
            &raw mut returned,
        )
    };
    // SAFETY: token was opened successfully and is closed exactly once.
    unsafe {
        CloseHandle(token);
    }
    read == 0 || elevated != 0
}

// ---------------------------------------------------------------------------
// Version and hex helpers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

impl Version {
    fn parse(value: &str) -> Result<Self, UpdateError> {
        let mut components = value.split('.');
        let major = parse_version_component(components.next(), value)?;
        let minor = parse_version_component(components.next(), value)?;
        let patch = parse_version_component(components.next(), value)?;
        if components.next().is_some() {
            return Err(UpdateError::InvalidVersion(value.to_owned()));
        }
        Ok(Self {
            major,
            minor,
            patch,
        })
    }

    fn text(self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// A valid older release signature must never authorize a downgrade (for
/// example, replaying last year's signed installer from a compromised page).
fn ensure_newer_than_installed(candidate: Version) -> Result<(), UpdateError> {
    let installed = Version::parse(env!("CARGO_PKG_VERSION"))?;
    if candidate <= installed {
        return Err(UpdateError::InvalidManifest(format!(
            "release {} is not newer than installed Sobia {}; downgrades and reinstall-through-updater are refused",
            candidate.text(),
            installed.text()
        )));
    }
    Ok(())
}

fn parse_version_component(component: Option<&str>, whole: &str) -> Result<u64, UpdateError> {
    let Some(component) = component else {
        return Err(UpdateError::InvalidVersion(whole.to_owned()));
    };
    if component.is_empty()
        || (component.len() > 1 && component.starts_with('0'))
        || !component.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(UpdateError::InvalidVersion(whole.to_owned()));
    }
    component
        .parse::<u64>()
        .map_err(|_| UpdateError::InvalidVersion(whole.to_owned()))
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// Strict lowercase-hex decoder for signatures, keys, and hashes.
fn decode_lower_hex<const N: usize>(hex: &str) -> Option<[u8; N]> {
    let bytes = hex.as_bytes();
    if bytes.len() != N.checked_mul(2)? {
        return None;
    }
    let mut decoded = [0_u8; N];
    for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let high = hex_value(pair[0])?;
        let low = hex_value(pair[1])?;
        decoded[index] = (high << 4) | low;
    }
    Some(decoded)
}

fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(encoded, "{byte:02x}");
    }
    encoded
}

fn is_lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
fn sha256_hex(bytes: &[u8]) -> String {
    let digest: [u8; 32] = Sha256::digest(bytes).into();
    encode_hex(&digest)
}

// ---------------------------------------------------------------------------
// Manifest and release validation
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestWire {
    schema: u32,
    version: String,
    tag: String,
    target: String,
    asset: String,
    sha256: String,
    size: u64,
    signature: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    size: u64,
}

/// The exact bytes signed by the release key (see the module documentation).
fn canonical_payload(candidate: &UpdateCandidate) -> String {
    let UpdateCandidate {
        version,
        tag,
        target,
        asset,
        sha256,
        size,
        signature: _,
    } = candidate;
    format!(
        "sobia-update-manifest-v1\nversion={version}\ntag={tag}\ntarget={target}\nasset={asset}\nsha256={sha256}\nsize={size}\n"
    )
}

fn is_valid_asset_name(asset: &str) -> bool {
    !asset.is_empty()
        && asset.len() <= MAX_ASSET_NAME_LEN
        && !asset.starts_with('.')
        && asset
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
        && asset.to_ascii_lowercase().ends_with(".exe")
}

/// Validate the candidate's fields and signature, returning its parsed version.
fn verify_candidate(
    candidate: &UpdateCandidate,
    public_key: &[u8; 32],
) -> Result<Version, UpdateError> {
    let version = Version::parse(&candidate.version).map_err(|_| {
        UpdateError::InvalidManifest(format!(
            "version {:?} is not a strict MAJOR.MINOR.PATCH number",
            candidate.version
        ))
    })?;
    if candidate.tag != format!("v{}", version.text()) {
        return Err(UpdateError::InvalidManifest(format!(
            "tag {:?} must be \"v{}\"",
            candidate.tag,
            version.text()
        )));
    }
    if candidate.target.is_empty()
        || candidate.target.len() > 64
        || !candidate.target.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
    {
        return Err(UpdateError::InvalidManifest(format!(
            "target {:?} is not a valid target name",
            candidate.target
        )));
    }
    if !is_valid_asset_name(&candidate.asset) {
        return Err(UpdateError::InvalidManifest(format!(
            "asset {:?} is not a plain .exe file name",
            candidate.asset
        )));
    }
    if !is_lower_hex(&candidate.sha256, 64) {
        return Err(UpdateError::InvalidManifest(
            "sha256 must be 64 lowercase hexadecimal characters".to_owned(),
        ));
    }
    if candidate.size == 0 || candidate.size > MAX_UPDATE_BYTES {
        return Err(UpdateError::InvalidManifest(format!(
            "size {} is outside 1..={MAX_UPDATE_BYTES} bytes",
            candidate.size
        )));
    }
    let Some(signature_bytes) = decode_lower_hex::<64>(&candidate.signature) else {
        return Err(UpdateError::InvalidManifest(
            "signature must be 128 lowercase hexadecimal characters".to_owned(),
        ));
    };
    let verifying_key = VerifyingKey::from_bytes(public_key).map_err(|_| {
        UpdateError::InvalidSigningKey("the key is not a valid Ed25519 public key".to_owned())
    })?;
    let signature = Signature::from_bytes(&signature_bytes);
    verifying_key
        .verify_strict(canonical_payload(candidate).as_bytes(), &signature)
        .map_err(|_| UpdateError::SignatureInvalid)?;
    if candidate.target != UPDATE_TARGET {
        return Err(UpdateError::WrongTarget {
            expected: UPDATE_TARGET,
            found: candidate.target.clone(),
        });
    }
    Ok(version)
}

fn parse_and_verify_manifest(
    bytes: &[u8],
    public_key: &[u8; 32],
) -> Result<UpdateCandidate, UpdateError> {
    let manifest: ManifestWire = serde_json::from_slice(bytes).map_err(|error| {
        UpdateError::InvalidManifest(format!("latest.json could not be parsed: {error}"))
    })?;
    if manifest.schema != MANIFEST_SCHEMA {
        return Err(UpdateError::InvalidManifest(format!(
            "unsupported schema {}; expected {MANIFEST_SCHEMA}",
            manifest.schema
        )));
    }
    let candidate = UpdateCandidate {
        version: manifest.version,
        tag: manifest.tag,
        target: manifest.target,
        asset: manifest.asset,
        sha256: manifest.sha256,
        size: manifest.size,
        signature: manifest.signature,
    };
    verify_candidate(&candidate, public_key)?;
    Ok(candidate)
}

fn version_from_tag(tag: &str) -> Result<Version, UpdateError> {
    let Some(rest) = tag.strip_prefix('v') else {
        return Err(UpdateError::InvalidRelease(format!(
            "release tag {tag:?} does not start with 'v'"
        )));
    };
    Version::parse(rest).map_err(|_| {
        UpdateError::InvalidRelease(format!("release tag {tag:?} is not vMAJOR.MINOR.PATCH"))
    })
}

fn check_against_release(
    candidate: &UpdateCandidate,
    release: &GithubRelease,
) -> Result<(), UpdateError> {
    if candidate.tag != release.tag_name {
        return Err(UpdateError::InvalidRelease(format!(
            "GitHub release tag {:?} does not match the signed manifest tag {:?}",
            release.tag_name, candidate.tag
        )));
    }
    let Some(asset) = release
        .assets
        .iter()
        .find(|asset| asset.name == candidate.asset)
    else {
        return Err(UpdateError::ReleaseAssetMismatch(format!(
            "{} is not attached to release {}",
            candidate.asset, release.tag_name
        )));
    };
    if asset.size != candidate.size {
        return Err(UpdateError::ReleaseAssetMismatch(format!(
            "GitHub lists {} bytes for {} but the signed manifest says {} bytes",
            asset.size, candidate.asset, candidate.size
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// HTTP and staging
// ---------------------------------------------------------------------------

fn configured_public_key() -> Result<Option<[u8; 32]>, UpdateError> {
    let configured = RELEASE_PUBLIC_KEY_HEX.trim();
    if configured.is_empty() {
        return Ok(None);
    }
    let Some(key) = decode_lower_hex::<32>(configured) else {
        return Err(UpdateError::InvalidSigningKey(
            "RELEASE_PUBLIC_KEY_HEX must be 64 lowercase hexadecimal characters".to_owned(),
        ));
    };
    Ok(Some(key))
}

fn require_public_key() -> Result<[u8; 32], UpdateError> {
    configured_public_key()?.ok_or(UpdateError::SigningKeyNotConfigured)
}

const fn platform_is_supported() -> bool {
    cfg!(all(target_os = "windows", target_arch = "x86_64"))
}

fn http_client(enforce_https: bool) -> Result<Client, UpdateError> {
    Client::builder()
        .https_only(enforce_https)
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| UpdateError::Network {
            what: "HTTP client setup",
            message: error.to_string(),
        })
}

fn download_url(download_base: &str, tag: &str, asset: &str) -> String {
    format!("{}/{tag}/{asset}", download_base.trim_end_matches('/'))
}

fn network_error(what: &'static str, error: &reqwest::Error) -> UpdateError {
    UpdateError::Network {
        what,
        message: error.to_string(),
    }
}

fn io_error(action: &'static str, path: &Path, error: &std::io::Error) -> UpdateError {
    UpdateError::Io {
        action,
        path: path.display().to_string(),
        message: error.to_string(),
    }
}

async fn send_get(
    client: &Client,
    url: &str,
    accept: &str,
    timeout: Duration,
    what: &'static str,
) -> Result<reqwest::Response, UpdateError> {
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
        .timeout(timeout)
        .send()
        .await
        .map_err(|error| network_error(what, &error))?;
    if !response.status().is_success() {
        return Err(UpdateError::Http {
            what,
            status: response.status().as_u16(),
        });
    }
    Ok(response)
}

async fn read_bounded(
    mut response: reqwest::Response,
    limit: u64,
    what: &'static str,
) -> Result<Vec<u8>, UpdateError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit)
    {
        return Err(UpdateError::ResponseTooLarge { what, limit });
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| network_error(what, &error))?
    {
        let next_len = u64::try_from(bytes.len())
            .unwrap_or(u64::MAX)
            .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
        if next_len > limit {
            return Err(UpdateError::ResponseTooLarge { what, limit });
        }
        bytes.extend_from_slice(chunk.as_ref());
    }
    Ok(bytes)
}

async fn get_bounded(
    client: &Client,
    url: &str,
    accept: &str,
    limit: u64,
    what: &'static str,
    timeout: Duration,
) -> Result<Vec<u8>, UpdateError> {
    let response = send_get(client, url, accept, timeout, what).await?;
    read_bounded(response, limit, what).await
}

async fn check_latest_with(
    client: &Client,
    api_latest_url: &str,
    download_base: &str,
    current: Version,
    public_key: &[u8; 32],
) -> Result<UpdateStatus, UpdateError> {
    let response = match send_get(
        client,
        api_latest_url,
        GITHUB_API_ACCEPT,
        METADATA_TIMEOUT,
        WHAT_RELEASE_CHECK,
    )
    .await
    {
        Ok(response) => response,
        // While the repository is private, GitHub answers unauthenticated
        // requests with 404. Report that honestly instead of "up to date".
        Err(UpdateError::Http { status: 404, .. }) => {
            return Ok(UpdateStatus::Unavailable {
                reason: UpdateUnavailable::no_public_release(),
            });
        }
        Err(error) => return Err(error),
    };
    let release_bytes = read_bounded(response, MAX_RELEASE_JSON_BYTES, WHAT_RELEASE_CHECK).await?;
    let release: GithubRelease = serde_json::from_slice(&release_bytes).map_err(|error| {
        UpdateError::InvalidRelease(format!("GitHub release data could not be read: {error}"))
    })?;
    if release.draft || release.prerelease {
        return Err(UpdateError::InvalidRelease(
            "the latest release is a draft or pre-release".to_owned(),
        ));
    }
    version_from_tag(&release.tag_name)?;
    if !release
        .assets
        .iter()
        .any(|asset| asset.name == MANIFEST_ASSET_NAME)
    {
        return Err(UpdateError::InvalidRelease(format!(
            "release {} has no {MANIFEST_ASSET_NAME} asset",
            release.tag_name
        )));
    }
    let manifest_url = download_url(download_base, &release.tag_name, MANIFEST_ASSET_NAME);
    let manifest_bytes = get_bounded(
        client,
        &manifest_url,
        OCTET_STREAM_ACCEPT,
        MAX_MANIFEST_BYTES,
        WHAT_MANIFEST,
        METADATA_TIMEOUT,
    )
    .await?;
    let candidate = parse_and_verify_manifest(&manifest_bytes, public_key)?;
    check_against_release(&candidate, &release)?;
    let candidate_version = Version::parse(&candidate.version).map_err(|_| {
        UpdateError::InvalidManifest("version is not strict MAJOR.MINOR.PATCH".to_owned())
    })?;
    let current_version = current.text();
    if candidate_version > current {
        Ok(UpdateStatus::Available {
            current_version,
            candidate,
        })
    } else {
        Ok(UpdateStatus::UpToDate {
            current_version,
            latest_version: candidate.version,
        })
    }
}

async fn drain_download(
    response: &mut reqwest::Response,
    file: &mut File,
    candidate: &UpdateCandidate,
    partial_path: &Path,
) -> Result<(), UpdateError> {
    let mut hasher = Sha256::new();
    let mut written: u64 = 0;
    loop {
        let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| network_error(WHAT_DOWNLOAD, &error))?
        else {
            break;
        };
        let chunk_len = u64::try_from(chunk.len()).unwrap_or(u64::MAX);
        written = written.saturating_add(chunk_len);
        if written > candidate.size {
            return Err(UpdateError::SizeMismatch {
                expected: candidate.size,
                actual: written,
            });
        }
        hasher.update(chunk.as_ref());
        file.write_all(chunk.as_ref())
            .map_err(|error| io_error("write the downloaded update", partial_path, &error))?;
    }
    if written != candidate.size {
        return Err(UpdateError::SizeMismatch {
            expected: candidate.size,
            actual: written,
        });
    }
    let digest: [u8; 32] = hasher.finalize().into();
    let actual = encode_hex(&digest);
    if actual != candidate.sha256 {
        return Err(UpdateError::HashMismatch {
            expected: candidate.sha256.clone(),
            actual,
        });
    }
    file.sync_all()
        .map_err(|error| io_error("flush the downloaded update", partial_path, &error))?;
    Ok(())
}

fn create_partial_file(directory: &Path, asset: &str) -> Result<(File, PathBuf), UpdateError> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    for attempt in 0_u32..8 {
        let filename = format!(".{asset}.{}.{nonce}-{attempt}.partial", std::process::id());
        let path = directory.join(filename);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(io_error("create the temporary update file", &path, &error));
            }
        }
    }
    Err(UpdateError::Io {
        action: "create a temporary update file",
        path: directory.display().to_string(),
        message: "no unique partial-file name was available".to_owned(),
    })
}

fn verify_staged_file(candidate: &UpdateCandidate, path: &Path) -> Result<(), UpdateError> {
    let metadata =
        fs::metadata(path).map_err(|error| io_error("inspect the staged update", path, &error))?;
    if !metadata.is_file() {
        return Err(UpdateError::Io {
            action: "inspect the staged update",
            path: path.display().to_string(),
            message: "the staged path is not a regular file".to_owned(),
        });
    }
    if metadata.len() != candidate.size {
        return Err(UpdateError::SizeMismatch {
            expected: candidate.size,
            actual: metadata.len(),
        });
    }
    let mut file =
        File::open(path).map_err(|error| io_error("read the staged update", path, &error))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| io_error("read the staged update", path, &error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    let actual = encode_hex(&digest);
    if actual != candidate.sha256 {
        return Err(UpdateError::HashMismatch {
            expected: candidate.sha256.clone(),
            actual,
        });
    }
    Ok(())
}

async fn download_and_verify_with(
    client: &Client,
    download_base: &str,
    candidate: &UpdateCandidate,
    staging_dir: &Path,
    public_key: &[u8; 32],
) -> Result<StagedUpdate, UpdateError> {
    let version = verify_candidate(candidate, public_key)?;
    let staging_root = staging_dir.join(format!("sobia-{}", version.text()));
    fs::create_dir_all(&staging_root)
        .map_err(|error| io_error("create the update staging directory", &staging_root, &error))?;
    let installer_path = staging_root.join(&candidate.asset);
    if installer_path.is_file() && verify_staged_file(candidate, &installer_path).is_ok() {
        return Ok(StagedUpdate {
            candidate: candidate.clone(),
            path: installer_path,
            bytes: candidate.size,
        });
    }

    let url = download_url(download_base, &candidate.tag, &candidate.asset);
    let mut response = send_get(
        client,
        &url,
        OCTET_STREAM_ACCEPT,
        DOWNLOAD_TIMEOUT,
        WHAT_DOWNLOAD,
    )
    .await?;
    if let Some(length) = response.content_length()
        && length != candidate.size
    {
        return Err(UpdateError::SizeMismatch {
            expected: candidate.size,
            actual: length,
        });
    }
    let (mut file, partial_path) = create_partial_file(&staging_root, &candidate.asset)?;
    let drain_result = drain_download(&mut response, &mut file, candidate, &partial_path).await;
    drop(file);
    if let Err(error) = drain_result {
        let _ = fs::remove_file(&partial_path);
        return Err(error);
    }
    if installer_path.exists() {
        fs::remove_file(&installer_path).map_err(|error| {
            let _ = fs::remove_file(&partial_path);
            io_error(
                "replace the previous staged update",
                &installer_path,
                &error,
            )
        })?;
    }
    if let Err(error) = fs::rename(&partial_path, &installer_path) {
        let _ = fs::remove_file(&partial_path);
        return Err(io_error(
            "finish staging the update",
            &installer_path,
            &error,
        ));
    }
    Ok(StagedUpdate {
        candidate: candidate.clone(),
        path: installer_path,
        bytes: candidate.size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::net::TcpListener;
    use std::thread;

    const TEST_SEED: [u8; 32] = [7_u8; 32];
    const INSTALLER_ASSET: &str = "Sobia_0.2.0_x64-setup.exe";
    const INSTALLER_BYTES: &[u8] = b"MZ-synthetic-sobia-installer-fixture";

    fn signing_key() -> SigningKey {
        SigningKey::from_bytes(&TEST_SEED)
    }

    fn test_public_key() -> [u8; 32] {
        signing_key().verifying_key().to_bytes()
    }

    fn resign(candidate: &mut UpdateCandidate) {
        let signature = signing_key().sign(canonical_payload(candidate).as_bytes());
        candidate.signature = encode_hex(&signature.to_bytes());
    }

    fn signed_candidate(version: &str, asset: &str, content: &[u8]) -> UpdateCandidate {
        let mut candidate = UpdateCandidate {
            version: version.to_owned(),
            tag: format!("v{version}"),
            target: UPDATE_TARGET.to_owned(),
            asset: asset.to_owned(),
            sha256: sha256_hex(content),
            size: u64::try_from(content.len()).unwrap(),
            signature: String::new(),
        };
        resign(&mut candidate);
        candidate
    }

    fn manifest_json(candidate: &UpdateCandidate) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "schema": MANIFEST_SCHEMA,
            "version": candidate.version,
            "tag": candidate.tag,
            "target": candidate.target,
            "asset": candidate.asset,
            "sha256": candidate.sha256,
            "size": candidate.size,
            "signature": candidate.signature,
        }))
        .unwrap()
    }

    fn release_fields(tag: &str, candidate: &UpdateCandidate) -> serde_json::Value {
        serde_json::json!({
            "tag_name": tag,
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name": MANIFEST_ASSET_NAME, "size": 1},
                {"name": candidate.asset, "size": candidate.size},
            ],
        })
    }

    #[test]
    fn canonical_payload_matches_the_documented_format() {
        let candidate = UpdateCandidate {
            version: "0.2.0".to_owned(),
            tag: "v0.2.0".to_owned(),
            target: "windows-x86_64".to_owned(),
            asset: "Sobia_0.2.0_x64-setup.exe".to_owned(),
            sha256: "ab".repeat(32),
            size: 1234,
            signature: String::new(),
        };
        let expected = format!(
            "sobia-update-manifest-v1\nversion=0.2.0\ntag=v0.2.0\ntarget=windows-x86_64\nasset=Sobia_0.2.0_x64-setup.exe\nsha256={}\nsize=1234\n",
            "ab".repeat(32)
        );
        assert_eq!(canonical_payload(&candidate), expected);
    }

    #[test]
    fn version_ordering_is_numeric_and_parsing_is_strict() {
        let version = |value: &str| Version::parse(value).unwrap();
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert_eq!(
            version("0.1.0"),
            Version {
                major: 0,
                minor: 1,
                patch: 0
            }
        );
        for invalid in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "01.2.3",
            "1.02.3",
            "1.2.3-beta.1",
            "1.2.x",
            " 1.2.3",
        ] {
            assert!(
                Version::parse(invalid).is_err(),
                "expected {invalid:?} to be rejected"
            );
        }
    }

    #[test]
    fn signed_manifest_verifies_and_tampering_is_rejected() {
        let candidate = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        let bytes = manifest_json(&candidate);
        assert_eq!(
            parse_and_verify_manifest(&bytes, &test_public_key()).unwrap(),
            candidate
        );

        let mut tampered: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        tampered["size"] = serde_json::json!(candidate.size + 1);
        let tampered = serde_json::to_vec(&tampered).unwrap();
        assert!(matches!(
            parse_and_verify_manifest(&tampered, &test_public_key()),
            Err(UpdateError::SignatureInvalid)
        ));

        let mut changed_signature: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        changed_signature["signature"] = serde_json::json!(encode_hex(&[0_u8; 64]));
        let changed_signature = serde_json::to_vec(&changed_signature).unwrap();
        assert!(matches!(
            parse_and_verify_manifest(&changed_signature, &test_public_key()),
            Err(UpdateError::SignatureInvalid)
        ));

        let other_key = SigningKey::from_bytes(&[8_u8; 32])
            .verifying_key()
            .to_bytes();
        assert!(matches!(
            parse_and_verify_manifest(&bytes, &other_key),
            Err(UpdateError::SignatureInvalid)
        ));

        let mut wrong_schema: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        wrong_schema["schema"] = serde_json::json!(2);
        assert!(matches!(
            parse_and_verify_manifest(
                &serde_json::to_vec(&wrong_schema).unwrap(),
                &test_public_key()
            ),
            Err(UpdateError::InvalidManifest(_))
        ));

        let mut unknown_field: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        unknown_field["notes"] = serde_json::json!("not signed");
        assert!(matches!(
            parse_and_verify_manifest(
                &serde_json::to_vec(&unknown_field).unwrap(),
                &test_public_key()
            ),
            Err(UpdateError::InvalidManifest(_))
        ));
    }

    #[test]
    fn manifest_validation_rejects_bad_fields_and_other_targets() {
        let good = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        let invalid_manifests = [
            {
                let mut bad = good.clone();
                bad.asset = "../Sobia_0.2.0_x64-setup.exe".to_owned();
                bad
            },
            {
                let mut bad = good.clone();
                bad.asset = "Sobia_0.2.0_x64-setup.msi".to_owned();
                bad
            },
            {
                let mut bad = good.clone();
                bad.sha256 = bad.sha256.to_ascii_uppercase();
                bad
            },
            {
                let mut bad = good.clone();
                bad.size = 0;
                bad
            },
            {
                let mut bad = good.clone();
                bad.version = "0.2".to_owned();
                bad.tag = "v0.2".to_owned();
                bad
            },
            {
                let mut bad = good.clone();
                bad.tag = "v0.2.1".to_owned();
                bad
            },
        ];
        for mut invalid in invalid_manifests {
            resign(&mut invalid);
            assert!(matches!(
                parse_and_verify_manifest(&manifest_json(&invalid), &test_public_key()),
                Err(UpdateError::InvalidManifest(_))
            ));
        }

        let mut other_target = good;
        other_target.target = "linux-x86_64".to_owned();
        resign(&mut other_target);
        assert!(matches!(
            parse_and_verify_manifest(&manifest_json(&other_target), &test_public_key()),
            Err(UpdateError::WrongTarget { .. })
        ));
    }

    #[test]
    fn manifest_must_match_release_tag_asset_and_size() {
        let candidate = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        let release = GithubRelease {
            tag_name: candidate.tag.clone(),
            draft: false,
            prerelease: false,
            assets: vec![
                GithubAsset {
                    name: MANIFEST_ASSET_NAME.to_owned(),
                    size: 1,
                },
                GithubAsset {
                    name: candidate.asset.clone(),
                    size: candidate.size,
                },
            ],
        };
        assert!(check_against_release(&candidate, &release).is_ok());

        let wrong_tag = GithubRelease {
            tag_name: "v0.2.1".to_owned(),
            ..release
        };
        assert!(matches!(
            check_against_release(&candidate, &wrong_tag),
            Err(UpdateError::InvalidRelease(_))
        ));

        let wrong_size = GithubRelease {
            tag_name: candidate.tag.clone(),
            draft: false,
            prerelease: false,
            assets: vec![GithubAsset {
                name: candidate.asset.clone(),
                size: candidate.size - 1,
            }],
        };
        assert!(matches!(
            check_against_release(&candidate, &wrong_size),
            Err(UpdateError::ReleaseAssetMismatch(_))
        ));

        let missing_asset = GithubRelease {
            assets: vec![GithubAsset {
                name: MANIFEST_ASSET_NAME.to_owned(),
                size: 1,
            }],
            ..wrong_size
        };
        assert!(matches!(
            check_against_release(&candidate, &missing_asset),
            Err(UpdateError::ReleaseAssetMismatch(_))
        ));
    }

    #[test]
    fn status_json_has_the_documented_shape() {
        let candidate = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        assert_eq!(
            candidate.release_url(),
            "https://github.com/yousefelsawy/sobia/releases/tag/v0.2.0"
        );
        let status = UpdateStatus::Available {
            current_version: "0.1.0".to_owned(),
            candidate,
        };
        let value = serde_json::to_value(&status).unwrap();
        assert_eq!(value["state"], "available");
        assert_eq!(value["currentVersion"], "0.1.0");
        assert_eq!(value["candidate"]["asset"], INSTALLER_ASSET);
        assert_eq!(value["candidate"]["sha256"], sha256_hex(INSTALLER_BYTES));
        let round_trip: UpdateStatus = serde_json::from_value(value).unwrap();
        assert_eq!(round_trip, status);

        let unavailable = UpdateStatus::Unavailable {
            reason: UpdateUnavailable::no_public_release(),
        };
        let value = serde_json::to_value(&unavailable).unwrap();
        assert_eq!(value["state"], "unavailable");
        assert_eq!(value["reason"]["code"], "noPublicRelease");
        assert!(value["reason"]["message"].is_string());
    }

    struct StubServer {
        base_url: String,
    }

    impl StubServer {
        fn start(routes: Vec<(&'static str, Vec<u8>)>) -> Self {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let base_url = format!("http://{}", listener.local_addr().unwrap());
            thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let mut request = Vec::new();
                    let mut buffer = [0_u8; 1024];
                    while let Ok(read) = stream.read(&mut buffer) {
                        if read == 0 {
                            break;
                        }
                        request.extend_from_slice(&buffer[..read]);
                        if request.windows(4).any(|window| window == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let path = request
                        .split(|&byte| byte == b'\n')
                        .next()
                        .and_then(|line| line.split(|&byte| byte == b' ').nth(1))
                        .and_then(|path| std::str::from_utf8(path).ok())
                        .unwrap_or("");
                    let (status, body): (&str, &[u8]) = routes
                        .iter()
                        .find(|(route, _)| *route == path)
                        .map_or(("404 Not Found", b"not found".as_slice()), |(_, body)| {
                            ("200 OK", body.as_slice())
                        });
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(body);
                    let _ = stream.flush();
                }
            });
            Self { base_url }
        }

        fn url(&self, path: &str) -> String {
            format!("{}{path}", self.base_url)
        }
    }

    fn routes_for(candidate: &UpdateCandidate, asset_bytes: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (
                "/releases/latest",
                serde_json::to_vec(&release_fields(&candidate.tag, candidate)).unwrap(),
            ),
            (
                "/releases/download/v0.2.0/latest.json",
                manifest_json(candidate),
            ),
            (
                "/releases/download/v0.2.0/Sobia_0.2.0_x64-setup.exe",
                asset_bytes.to_vec(),
            ),
        ]
    }

    #[tokio::test]
    async fn check_and_download_round_trip_against_a_synthetic_release() {
        let candidate = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        let server = StubServer::start(routes_for(&candidate, INSTALLER_BYTES));
        let client = http_client(false).unwrap();
        let current = Version::parse("0.1.0").unwrap();
        let status = check_latest_with(
            &client,
            &server.url("/releases/latest"),
            &server.url("/releases/download"),
            current,
            &test_public_key(),
        )
        .await
        .unwrap();
        let UpdateStatus::Available {
            current_version,
            candidate: offered,
        } = status
        else {
            panic!("expected an available update, got {status:?}");
        };
        assert_eq!(current_version, "0.1.0");
        assert_eq!(offered, candidate);

        let staging = tempfile::tempdir().unwrap();
        let staged = download_and_verify_with(
            &client,
            &server.url("/releases/download"),
            &offered,
            staging.path(),
            &test_public_key(),
        )
        .await
        .unwrap();
        assert_eq!(staged.candidate, candidate);
        assert_eq!(staged.bytes, candidate.size);
        assert_eq!(std::fs::read(&staged.path).unwrap(), INSTALLER_BYTES);
        assert_eq!(
            staged.path.parent().unwrap().file_name().unwrap(),
            std::ffi::OsStr::new("sobia-0.2.0")
        );
        assert_eq!(
            staged.path.file_name().unwrap(),
            std::ffi::OsStr::new(INSTALLER_ASSET)
        );

        // A second call reuses the verified staged file without another request.
        let again = download_and_verify_with(
            &client,
            &server.url("/releases/download"),
            &offered,
            staging.path(),
            &test_public_key(),
        )
        .await
        .unwrap();
        assert_eq!(again.path, staged.path);
    }

    #[tokio::test]
    async fn missing_public_release_is_unavailable_not_up_to_date() {
        let server = StubServer::start(Vec::new());
        let client = http_client(false).unwrap();
        let status = check_latest_with(
            &client,
            &server.url("/releases/latest"),
            &server.url("/releases/download"),
            Version::parse("0.1.0").unwrap(),
            &test_public_key(),
        )
        .await
        .unwrap();
        let UpdateStatus::Unavailable { reason } = status else {
            panic!("expected Unavailable, got {status:?}");
        };
        assert_eq!(reason.code, UpdateUnavailableCode::NoPublicRelease);
    }

    #[tokio::test]
    async fn equal_or_older_latest_release_is_up_to_date() {
        let candidate = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        let server = StubServer::start(routes_for(&candidate, INSTALLER_BYTES));
        let client = http_client(false).unwrap();
        for current in ["0.2.0", "0.3.0"] {
            let status = check_latest_with(
                &client,
                &server.url("/releases/latest"),
                &server.url("/releases/download"),
                Version::parse(current).unwrap(),
                &test_public_key(),
            )
            .await
            .unwrap();
            assert!(
                matches!(status, UpdateStatus::UpToDate { .. }),
                "{status:?}"
            );
        }
    }

    #[tokio::test]
    async fn tampered_download_is_rejected_and_the_partial_file_is_removed() {
        let candidate = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        let mut tampered = INSTALLER_BYTES.to_vec();
        tampered[0] ^= 0xff;
        let server = StubServer::start(routes_for(&candidate, &tampered));
        let client = http_client(false).unwrap();
        let staging = tempfile::tempdir().unwrap();
        let error = download_and_verify_with(
            &client,
            &server.url("/releases/download"),
            &candidate,
            staging.path(),
            &test_public_key(),
        )
        .await
        .unwrap_err();
        assert!(
            matches!(error, UpdateError::HashMismatch { .. }),
            "{error:?}"
        );
        let staged_dir = staging.path().join("sobia-0.2.0");
        let leftovers: Vec<_> = std::fs::read_dir(&staged_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(leftovers.is_empty(), "unexpected files: {leftovers:?}");
    }

    #[tokio::test]
    async fn wrong_download_length_is_rejected_without_staging_a_file() {
        let candidate = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        let server = StubServer::start(routes_for(&candidate, &INSTALLER_BYTES[..8]));
        let client = http_client(false).unwrap();
        let staging = tempfile::tempdir().unwrap();
        let error = download_and_verify_with(
            &client,
            &server.url("/releases/download"),
            &candidate,
            staging.path(),
            &test_public_key(),
        )
        .await
        .unwrap_err();
        assert!(
            matches!(error, UpdateError::SizeMismatch { .. }),
            "{error:?}"
        );
        let staged_dir = staging.path().join("sobia-0.2.0");
        let leftovers: Vec<_> = std::fs::read_dir(&staged_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(leftovers.is_empty(), "unexpected files: {leftovers:?}");
    }

    #[test]
    fn download_rejects_a_forged_candidate_before_any_request() {
        let mut candidate = signed_candidate("0.2.0", INSTALLER_ASSET, INSTALLER_BYTES);
        candidate.sha256 = "0".repeat(64);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let staging = tempfile::tempdir().unwrap();
        let error = runtime
            .block_on(download_and_verify_with(
                &http_client(false).unwrap(),
                "http://127.0.0.1:1/releases/download",
                &candidate,
                staging.path(),
                &test_public_key(),
            ))
            .unwrap_err();
        assert!(matches!(error, UpdateError::SignatureInvalid), "{error:?}");
        assert!(std::fs::read_dir(staging.path()).unwrap().next().is_none());
    }
}
