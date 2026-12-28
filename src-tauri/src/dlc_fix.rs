//! Opt-in download of the community DLC compatibility fix for LMB 0.9.x.
//!
//! Sobia does not bundle, mirror, re-host, or compile this third-party DLL.
//! The user explicitly downloads the pinned release asset from the upstream
//! GitHub repository; Sobia verifies its SHA-256 and extracts exactly one named
//! runtime DLL into Sobia's application-data directory. The only LMB setting
//! changed is `[overrides] LARP_RUNTIME_DLL = "<absolute path>"`, through the
//! adapter's normal strict-TOML, lock, backup and read-back transaction.
//!
//! Only the DLC `larp_runtime.dll` is handled here. The `TrueKeys` bridge from the
//! same upstream release is deliberately outside this module's scope.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::read::DeflateDecoder;
use reqwest::redirect::Policy;
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const SOURCE_REPOSITORY: &str = "nevardasilva/lmb-truekeys-bridge";
pub const RELEASE_TAG: &str = "v1.0.0";
pub const RELEASE_URL: &str =
    "https://github.com/nevardasilva/lmb-truekeys-bridge/releases/tag/v1.0.0";
pub const ASSET_NAME: &str = "larp_runtime.zip";
pub const ASSET_DOWNLOAD_URL: &str =
    "https://github.com/nevardasilva/lmb-truekeys-bridge/releases/download/v1.0.0/larp_runtime.zip";
pub const ASSET_SIZE: u64 = 15_748_957;
pub const ASSET_SHA256: &str = "96888a447233a9974b9b2c278960a0744958547ccf8b9debf934beab5a83d903";
pub const DLL_NAME: &str = "larp_runtime.dll";
pub const DLL_SIZE: usize = 39_735_808;
pub const DLL_SHA256: &str = "18a512b6eea9b40fd72171d2ff272712d2a758c9f6d4dc4091bbe15a45e28f93";
pub const UPSTREAM_LICENSE: &str = "GPL-3.0-or-later";
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DlcFixError {
    pub code: &'static str,
    pub message: String,
}

impl DlcFixError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for DlcFixError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DlcFixStatus {
    /// Upstream GitHub repository, shown verbatim in the launcher.
    pub source_repository: &'static str,
    pub release_tag: &'static str,
    pub release_url: &'static str,
    pub asset_name: &'static str,
    pub asset_sha256: &'static str,
    pub license: &'static str,
    /// Absolute path to Sobia's verified managed copy (forward slashes).
    pub managed_dll_path: String,
    /// True only when the managed file exists and matches the pinned SHA-256.
    pub dll_ready: bool,
    /// Current raw `LARP_RUNTIME_DLL` value in `lmb.toml`, if any.
    pub override_path: Option<String>,
    /// Override points at Sobia's managed verified copy.
    pub active: bool,
    /// Some other `LARP_RUNTIME_DLL` value is configured; Sobia will not replace it.
    pub foreign_override: bool,
}

pub fn managed_dll_path(data_dir: &Path) -> PathBuf {
    data_dir.join("dlc-fix").join(RELEASE_TAG).join(DLL_NAME)
}

fn slash_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn same_path(left: &str, right: &str) -> bool {
    left.trim()
        .replace('\\', "/")
        .eq_ignore_ascii_case(&right.replace('\\', "/"))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn managed_file_ready(data_dir: &Path) -> bool {
    let path = managed_dll_path(data_dir);
    let Ok(metadata) = fs::metadata(&path) else {
        return false;
    };
    if !metadata.is_file() || metadata.len() != DLL_SIZE as u64 {
        return false;
    }
    fs::read(path).is_ok_and(|bytes| bytes.len() == DLL_SIZE && sha256_hex(&bytes) == DLL_SHA256)
}

pub fn status(data_dir: &Path, root: &Path) -> DlcFixStatus {
    let managed = slash_path(&managed_dll_path(data_dir));
    let override_path = sobia_lmb::runtime_dll_override(root);
    let dll_ready = managed_file_ready(data_dir);
    let points_to_managed = override_path
        .as_deref()
        .is_some_and(|value| same_path(value, &managed));
    DlcFixStatus {
        source_repository: SOURCE_REPOSITORY,
        release_tag: RELEASE_TAG,
        release_url: RELEASE_URL,
        asset_name: ASSET_NAME,
        asset_sha256: ASSET_SHA256,
        license: UPSTREAM_LICENSE,
        managed_dll_path: managed,
        dll_ready,
        active: dll_ready && points_to_managed,
        foreign_override: override_path.is_some() && !points_to_managed,
        override_path,
    }
}

pub fn override_matches_managed(data_dir: &Path, value: &str) -> bool {
    same_path(value, &slash_path(&managed_dll_path(data_dir)))
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, DlcFixError> {
    let raw: [u8; 2] = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| DlcFixError::new("dlcFixInvalidArchive", "The DLC archive is truncated."))?
        .try_into()
        .map_err(|_| DlcFixError::new("dlcFixInvalidArchive", "The DLC archive is malformed."))?;
    Ok(u16::from_le_bytes(raw))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, DlcFixError> {
    let raw: [u8; 4] = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| DlcFixError::new("dlcFixInvalidArchive", "The DLC archive is truncated."))?
        .try_into()
        .map_err(|_| DlcFixError::new("dlcFixInvalidArchive", "The DLC archive is malformed."))?;
    Ok(u32::from_le_bytes(raw))
}

/// Extract only the named runtime DLL from a plain (non-ZIP64, unencrypted)
/// archive. Other entries are ignored, never written or executed. CRC, size,
/// compression method and the path of the selected entry are all checked.
pub(crate) fn extract_named_dll(archive: &[u8]) -> Result<Vec<u8>, DlcFixError> {
    if archive.len() < 22 {
        return Err(DlcFixError::new(
            "dlcFixInvalidArchive",
            "The DLC archive is too small.",
        ));
    }
    let search_start = archive.len().saturating_sub(65_557);
    let mut eocd = None;
    for offset in (search_start..=archive.len() - 22).rev() {
        if read_u32(archive, offset)? == 0x0605_4b50 {
            let comment = usize::from(read_u16(archive, offset + 20)?);
            if offset + 22 + comment == archive.len() {
                eocd = Some(offset);
                break;
            }
        }
    }
    let eocd = eocd.ok_or_else(|| {
        DlcFixError::new("dlcFixInvalidArchive", "The DLC archive has no end record.")
    })?;
    let disk = read_u16(archive, eocd + 4)?;
    let cd_disk = read_u16(archive, eocd + 6)?;
    let entries_on_disk = read_u16(archive, eocd + 8)?;
    let entries_total = read_u16(archive, eocd + 10)?;
    let cd_size = read_u32(archive, eocd + 12)? as usize;
    let cd_offset = read_u32(archive, eocd + 16)? as usize;
    if disk != 0
        || cd_disk != 0
        || entries_on_disk != entries_total
        || entries_total == u16::MAX
        || cd_size == u32::MAX as usize
        || cd_offset == u32::MAX as usize
    {
        return Err(DlcFixError::new(
            "dlcFixInvalidArchive",
            "The DLC archive uses an unsupported multi-disk or ZIP64 layout.",
        ));
    }
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|end| *end <= eocd)
        .ok_or_else(|| {
            DlcFixError::new(
                "dlcFixInvalidArchive",
                "The DLC archive directory is out of bounds.",
            )
        })?;
    let mut position = cd_offset;
    let mut selected: Option<(u16, u16, u32, usize, usize, usize)> = None;
    for _ in 0..entries_total {
        if position + 46 > cd_end || read_u32(archive, position)? != 0x0201_4b50 {
            return Err(DlcFixError::new(
                "dlcFixInvalidArchive",
                "The DLC archive directory is damaged.",
            ));
        }
        let flags = read_u16(archive, position + 8)?;
        let method = read_u16(archive, position + 10)?;
        let crc = read_u32(archive, position + 16)?;
        let compressed = read_u32(archive, position + 20)?;
        let uncompressed = read_u32(archive, position + 24)?;
        let name_len = usize::from(read_u16(archive, position + 28)?);
        let extra_len = usize::from(read_u16(archive, position + 30)?);
        let comment_len = usize::from(read_u16(archive, position + 32)?);
        let local_offset = read_u32(archive, position + 42)?;
        let name_start = position + 46;
        let name_end = name_start
            .checked_add(name_len)
            .filter(|end| *end <= cd_end)
            .ok_or_else(|| {
                DlcFixError::new(
                    "dlcFixInvalidArchive",
                    "The DLC archive contains a truncated entry name.",
                )
            })?;
        let name = std::str::from_utf8(&archive[name_start..name_end]).map_err(|_| {
            DlcFixError::new(
                "dlcFixInvalidArchive",
                "The DLC archive contains a non-UTF-8 entry name.",
            )
        })?;
        let simplified = name.replace('\\', "/");
        if simplified == DLL_NAME || simplified.ends_with(&format!("/{DLL_NAME}")) {
            if flags & 0x0001 != 0 {
                return Err(DlcFixError::new(
                    "dlcFixInvalidArchive",
                    "The DLC archive entry is encrypted.",
                ));
            }
            if selected.is_some()
                || compressed == u32::MAX
                || uncompressed == u32::MAX
                || local_offset == u32::MAX
            {
                return Err(DlcFixError::new(
                    "dlcFixInvalidArchive",
                    "The DLC archive has duplicate or unsupported runtime entries.",
                ));
            }
            if usize::try_from(uncompressed).unwrap_or(usize::MAX) > DLL_SIZE {
                return Err(DlcFixError::new(
                    "dlcFixInvalidArchive",
                    "The DLC runtime entry is unexpectedly large.",
                ));
            }
            selected = Some((
                flags,
                method,
                crc,
                compressed as usize,
                uncompressed as usize,
                local_offset as usize,
            ));
        }
        position = name_end
            .checked_add(extra_len)
            .and_then(|value| value.checked_add(comment_len))
            .filter(|end| *end <= cd_end)
            .ok_or_else(|| {
                DlcFixError::new(
                    "dlcFixInvalidArchive",
                    "The DLC archive entry metadata is out of bounds.",
                )
            })?;
    }
    if position != cd_end {
        return Err(DlcFixError::new(
            "dlcFixInvalidArchive",
            "The DLC archive directory size does not match.",
        ));
    }
    let (flags, method, crc, compressed, uncompressed, local_offset) =
        selected.ok_or_else(|| {
            DlcFixError::new(
                "dlcFixInvalidArchive",
                "The DLC archive does not contain larp_runtime.dll.",
            )
        })?;
    if flags & 0x0008 != 0 {
        // A data descriptor is fine: the central directory carries the finalized sizes and CRC.
    }
    let local_header_end = local_offset
        .checked_add(30)
        .filter(|end| *end <= archive.len())
        .ok_or_else(|| {
            DlcFixError::new(
                "dlcFixInvalidArchive",
                "The DLC runtime local header is out of bounds.",
            )
        })?;
    if read_u32(archive, local_offset)? != 0x0403_4b50 {
        return Err(DlcFixError::new(
            "dlcFixInvalidArchive",
            "The DLC runtime local header is invalid.",
        ));
    }
    let local_name = usize::from(read_u16(archive, local_offset + 26)?);
    let local_extra = usize::from(read_u16(archive, local_offset + 28)?);
    let data_start = local_header_end
        .checked_add(local_name)
        .and_then(|value| value.checked_add(local_extra))
        .ok_or_else(|| {
            DlcFixError::new(
                "dlcFixInvalidArchive",
                "The DLC runtime data offset is invalid.",
            )
        })?;
    let data_end = data_start
        .checked_add(compressed)
        .filter(|end| *end <= archive.len())
        .ok_or_else(|| {
            DlcFixError::new("dlcFixInvalidArchive", "The DLC runtime data is truncated.")
        })?;
    let compressed_bytes = &archive[data_start..data_end];
    let mut output = Vec::with_capacity(uncompressed);
    match method {
        0 => {
            if compressed != uncompressed {
                return Err(DlcFixError::new(
                    "dlcFixInvalidArchive",
                    "The stored DLC runtime has inconsistent sizes.",
                ));
            }
            output.extend_from_slice(compressed_bytes);
        }
        8 => {
            DeflateDecoder::new(compressed_bytes)
                .take((DLL_SIZE as u64) + 1)
                .read_to_end(&mut output)
                .map_err(|_| {
                    DlcFixError::new(
                        "dlcFixInvalidArchive",
                        "The DLC runtime could not be decompressed.",
                    )
                })?;
        }
        _ => {
            return Err(DlcFixError::new(
                "dlcFixInvalidArchive",
                "The DLC runtime uses an unsupported compression method.",
            ));
        }
    }
    if output.len() != uncompressed || output.len() > DLL_SIZE || crc32fast::hash(&output) != crc {
        return Err(DlcFixError::new(
            "dlcFixInvalidArchive",
            "The DLC runtime failed its size or CRC check.",
        ));
    }
    Ok(output)
}

pub fn extract_runtime_dll(archive: &[u8]) -> Result<Vec<u8>, DlcFixError> {
    let dll = extract_named_dll(archive)?;
    if dll.len() != DLL_SIZE || sha256_hex(&dll) != DLL_SHA256 {
        return Err(DlcFixError::new(
            "dlcFixUnexpectedRuntime",
            "The downloaded release did not contain the pinned larp_runtime.dll build. Nothing was installed.",
        ));
    }
    Ok(dll)
}

fn write_managed_dll(data_dir: &Path, dll: &[u8]) -> Result<(), DlcFixError> {
    let target = managed_dll_path(data_dir);
    let parent = target.parent().ok_or_else(|| {
        DlcFixError::new(
            "dlcFixWriteFailed",
            "Sobia could not determine its DLC-fix folder.",
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        DlcFixError::new(
            "dlcFixWriteFailed",
            format!("Could not create Sobia's DLC-fix folder: {error}"),
        )
    })?;
    if managed_file_ready(data_dir) {
        return Ok(());
    }
    let temp = parent.join(format!(
        ".larp_runtime.tmp-{}-{}",
        std::process::id(),
        now_millis()
    ));
    let result = (|| -> Result<(), std::io::Error> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(dll)?;
        file.sync_all()?;
        drop(file);
        if target.exists() {
            fs::remove_file(&target)?;
        }
        fs::rename(&temp, &target)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temp);
        return Err(DlcFixError::new(
            "dlcFixWriteFailed",
            format!("Could not store Sobia's verified DLC fix: {error}"),
        ));
    }
    if managed_file_ready(data_dir) {
        Ok(())
    } else {
        let _ = fs::remove_file(&target);
        Err(DlcFixError::new(
            "dlcFixWriteFailed",
            "The stored DLC fix did not match its pinned SHA-256; it was removed.",
        ))
    }
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis())
}

/// Download the pinned upstream release, verify the archive and extracted DLL
/// hashes, then atomically store only `larp_runtime.dll` in Sobia app data.
/// Never touches `lmb.toml`; the caller applies the override after the game is
/// closed and only if the user chose to enable the fix.
pub async fn download_and_install(data_dir: &Path) -> Result<(), DlcFixError> {
    if managed_file_ready(data_dir) {
        return Ok(());
    }
    let client = ClientBuilder::build_client()?;
    let mut response = client
        .get(ASSET_DOWNLOAD_URL)
        .header(
            reqwest::header::USER_AGENT,
            concat!("Sobia/", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .map_err(|error| {
            DlcFixError::new(
                "dlcFixDownloadFailed",
                format!("Could not reach the upstream GitHub release: {error}"),
            )
        })?;
    if !response.status().is_success() {
        return Err(DlcFixError::new(
            "dlcFixDownloadFailed",
            format!(
                "The upstream DLC release returned HTTP {}. Nothing was installed.",
                response.status().as_u16()
            ),
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length != ASSET_SIZE)
    {
        return Err(DlcFixError::new(
            "dlcFixDownloadFailed",
            "The upstream DLC asset size does not match the pinned release. Nothing was installed.",
        ));
    }
    let asset_len = usize::try_from(ASSET_SIZE).map_err(|_| {
        DlcFixError::new(
            "dlcFixDownloadFailed",
            "The pinned DLC asset size is not addressable on this computer.",
        )
    })?;
    let mut archive = Vec::with_capacity(asset_len);
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        DlcFixError::new(
            "dlcFixDownloadFailed",
            format!("The DLC-fix download was interrupted: {error}"),
        )
    })? {
        if archive.len().saturating_add(chunk.len()) > asset_len {
            return Err(DlcFixError::new(
                "dlcFixDownloadFailed",
                "The upstream DLC asset exceeded its pinned size. Nothing was installed.",
            ));
        }
        archive.extend_from_slice(&chunk);
    }
    if archive.len() as u64 != ASSET_SIZE || sha256_hex(&archive) != ASSET_SHA256 {
        return Err(DlcFixError::new(
            "dlcFixUnexpectedArchive",
            "The downloaded larp_runtime.zip did not match the pinned SHA-256 for v1.0.0. Nothing was installed.",
        ));
    }
    let dll = extract_runtime_dll(&archive)?;
    write_managed_dll(data_dir, &dll)
}

struct ClientBuilder;

impl ClientBuilder {
    fn build_client() -> Result<reqwest::Client, DlcFixError> {
        reqwest::Client::builder()
            .https_only(true)
            .redirect(Policy::limited(5))
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(300))
            .build()
            .map_err(|error| {
                DlcFixError::new(
                    "dlcFixDownloadFailed",
                    format!("Could not initialize the download client: {error}"),
                )
            })
    }
}

#[cfg(test)]
#[allow(clippy::cast_possible_truncation)]
mod tests {
    use super::*;

    fn stored_zip(names_and_data: &[(&str, &[u8])], method: u16) -> Vec<u8> {
        let mut cd = Vec::new();
        let mut local = Vec::new();
        for (name, data) in names_and_data {
            let compressed = if method == 8 {
                let mut encoder =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
                encoder.write_all(data).unwrap();
                encoder.finish().unwrap()
            } else {
                data.to_vec()
            };
            let crc = crc32fast::hash(data);
            let offset = local.len() as u32;
            local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            local.extend_from_slice(&20u16.to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes());
            local.extend_from_slice(&method.to_le_bytes());
            local.extend_from_slice(&0u32.to_le_bytes());
            local.extend_from_slice(&crc.to_le_bytes());
            local.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            local.extend_from_slice(&(data.len() as u32).to_le_bytes());
            local.extend_from_slice(&(name.len() as u16).to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes());
            local.extend_from_slice(name.as_bytes());
            local.extend_from_slice(&compressed);
            cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&crc.to_le_bytes());
            cd.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&[0u8; 12]);
            cd.extend_from_slice(&offset.to_le_bytes());
            cd.extend_from_slice(name.as_bytes());
        }
        let cd_offset = local.len() as u32;
        let cd_size = cd.len() as u32;
        local.extend_from_slice(&cd);
        local.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        local.extend_from_slice(&[0u8; 4]);
        local.extend_from_slice(&(names_and_data.len() as u16).to_le_bytes());
        local.extend_from_slice(&(names_and_data.len() as u16).to_le_bytes());
        local.extend_from_slice(&cd_size.to_le_bytes());
        local.extend_from_slice(&cd_offset.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local
    }

    #[test]
    fn extracts_single_runtime_from_stored_and_deflated_archives() {
        let payload = b"dll bytes for extraction tests";
        for method in [0u16, 8] {
            let archive = stored_zip(
                &[("readme.txt", b"ignored"), ("larp_runtime.dll", payload)],
                method,
            );
            assert_eq!(extract_named_dll(&archive).unwrap(), payload);
        }
    }

    #[test]
    fn rejects_an_archive_without_the_named_runtime() {
        let archive = stored_zip(
            &[
                ("readme.txt", b"ignored"),
                ("tk_bridge.dll", b"not requested"),
            ],
            0,
        );
        assert_eq!(
            extract_named_dll(&archive).unwrap_err().code,
            "dlcFixInvalidArchive"
        );
    }

    #[test]
    fn rejects_corrupted_runtime_crc() {
        let mut archive = stored_zip(&[("larp_runtime.dll", b"runtime payload")], 0);
        let offset = archive
            .windows(11)
            .position(|window| window == b"runtime pay")
            .unwrap();
        archive[offset] ^= 0xff;
        assert_eq!(
            extract_named_dll(&archive).unwrap_err().code,
            "dlcFixInvalidArchive"
        );
    }

    #[test]
    fn rejects_truncated_and_duplicate_archives() {
        let archive = stored_zip(&[("larp_runtime.dll", b"first")], 0);
        assert_eq!(
            extract_named_dll(&archive[..archive.len() - 5])
                .unwrap_err()
                .code,
            "dlcFixInvalidArchive"
        );
        let duplicate = stored_zip(
            &[
                ("a/larp_runtime.dll", b"first"),
                ("b/larp_runtime.dll", b"second"),
            ],
            0,
        );
        assert_eq!(
            extract_named_dll(&duplicate).unwrap_err().code,
            "dlcFixInvalidArchive"
        );
    }

    #[test]
    fn pinned_release_metadata_is_well_formed() {
        assert_eq!(ASSET_SHA256.len(), 64);
        assert_eq!(DLL_SHA256.len(), 64);
        assert_eq!(SOURCE_REPOSITORY, "nevardasilva/lmb-truekeys-bridge");
        assert!(ASSET_DOWNLOAD_URL.ends_with("/v1.0.0/larp_runtime.zip"));
        assert!(
            RELEASE_URL
                .starts_with("https://github.com/nevardasilva/lmb-truekeys-bridge/releases/")
        );
        assert_eq!(UPSTREAM_LICENSE, "GPL-3.0-or-later");
    }

    #[test]
    fn managed_paths_compare_case_insensitively_and_across_separators() {
        assert!(same_path(
            "C:\\Sobia Data\\dlc-fix\\v1.0.0\\larp_runtime.dll",
            "c:/Sobia Data/dlc-fix/v1.0.0/larp_runtime.dll"
        ));
        assert!(!same_path(
            "C:/Other/larp_runtime.dll",
            "C:/Sobia/dlc-fix/v1.0.0/larp_runtime.dll"
        ));
    }

    #[test]
    #[ignore = "requires a manually downloaded pinned archive in SOBIA_DLC_TEST_ARCHIVE"]
    fn pinned_real_archive_extracts_the_expected_runtime() {
        let path = std::env::var("SOBIA_DLC_TEST_ARCHIVE").expect("archive path");
        let archive = fs::read(path).expect("archive bytes");
        assert_eq!(archive.len() as u64, ASSET_SIZE);
        assert_eq!(sha256_hex(&archive), ASSET_SHA256);
        let dll = extract_runtime_dll(&archive).expect("pinned runtime");
        assert_eq!(dll.len(), DLL_SIZE);
        assert_eq!(sha256_hex(&dll), DLL_SHA256);
    }

    #[tokio::test]
    #[ignore = "performs a real pinned GitHub release download into a temporary directory"]
    async fn live_download_installs_only_the_verified_runtime() {
        let directory = tempfile::tempdir().expect("temp data dir");
        download_and_install(directory.path())
            .await
            .expect("pinned download");
        assert!(managed_file_ready(directory.path()));
        let stored = managed_dll_path(directory.path());
        assert_eq!(fs::read(stored).expect("stored DLL").len(), DLL_SIZE);
    }
}
