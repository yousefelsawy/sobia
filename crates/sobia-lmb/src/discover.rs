use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::Value;

use crate::error::SobiaError;
use crate::model::{InstallInfo, LaunchPlan};

pub const SUPPORTED_LMB_VERSION: &str = "0.9.1";
pub const CONFIG_FILE: &str = "lmb.toml";
pub const LAUNCHER_FILE: &str = "larp-launcher.exe";
pub const RELEASE_MANIFEST_FILE: &str = "release-manifest.json";

const MANIFEST_LIMIT: u64 = 1 << 20;

#[derive(Debug, Clone)]
pub(crate) struct ManifestVersion {
    pub version: Option<String>,
    pub problem: Option<String>,
}

#[must_use]
pub fn inspect_install(root: &Path) -> InstallInfo {
    let manifest = manifest_version(root);
    let launcher_present = root.join(LAUNCHER_FILE).is_file();
    let config_present = root.join(CONFIG_FILE).is_file();
    let release_manifest_present = root.join(RELEASE_MANIFEST_FILE).is_file();
    let is_lmb = root.is_dir() && launcher_present && config_present;

    let mut read_only_reason = None;
    if !root.is_dir() {
        read_only_reason = Some("The selected folder does not exist.".into());
    } else if !launcher_present {
        read_only_reason = Some(format!(
            "{LAUNCHER_FILE} is missing. Choose a prepared LMB installation."
        ));
    } else if !config_present {
        read_only_reason = Some(format!(
            "{CONFIG_FILE} is missing. Start LMB once to create its settings."
        ));
    } else if !release_manifest_present {
        read_only_reason = Some(format!(
            "{RELEASE_MANIFEST_FILE} is missing, so Sobia cannot confirm this LMB version."
        ));
    } else if let Some(problem) = &manifest.problem {
        read_only_reason = Some(problem.clone());
    } else if manifest.version.as_deref() != Some(SUPPORTED_LMB_VERSION) {
        let found = manifest.version.as_deref().unwrap_or("unknown");
        read_only_reason = Some(format!(
            "Sobia's tested contract is LMB {SUPPORTED_LMB_VERSION}; this install reports {found}. Settings are read-only until that version is reviewed."
        ));
    }

    let supported = is_lmb && read_only_reason.is_none();
    InstallInfo {
        root: root.to_string_lossy().into_owned(),
        version: manifest.version,
        supported_contract: SUPPORTED_LMB_VERSION.into(),
        supported,
        is_lmb,
        launcher_present,
        config_present,
        release_manifest_present,
        read_only_reason,
    }
}

pub(crate) fn manifest_version(root: &Path) -> ManifestVersion {
    let path = root.join(RELEASE_MANIFEST_FILE);
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return ManifestVersion {
                version: None,
                problem: Some("release-manifest.json is missing.".into()),
            };
        }
        Err(error) => {
            return ManifestVersion {
                version: None,
                problem: Some(format!("Could not read release-manifest.json: {error}")),
            };
        }
    };
    let length = match file.metadata() {
        Ok(metadata) => metadata.len(),
        Err(error) => {
            return ManifestVersion {
                version: None,
                problem: Some(format!("Could not inspect release-manifest.json: {error}")),
            };
        }
    };
    if length > MANIFEST_LIMIT {
        return ManifestVersion {
            version: None,
            problem: Some("release-manifest.json is larger than expected.".into()),
        };
    }
    let mut bytes = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
    // Bound the read independently of the metadata: a file can grow between
    // the check and the read. Never allocate more than the limit plus one.
    if let Err(error) = file.take(MANIFEST_LIMIT + 1).read_to_end(&mut bytes) {
        return ManifestVersion {
            version: None,
            problem: Some(format!("Could not read release-manifest.json: {error}")),
        };
    }
    if bytes.len() as u64 > MANIFEST_LIMIT {
        return ManifestVersion {
            version: None,
            problem: Some("release-manifest.json is larger than expected.".into()),
        };
    }
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return ManifestVersion {
            version: None,
            problem: Some("release-manifest.json is not valid JSON.".into()),
        };
    };
    let Some(version) = value.get("version").and_then(Value::as_str) else {
        return ManifestVersion {
            version: None,
            problem: Some("release-manifest.json has no version field.".into()),
        };
    };
    let version = version.trim().trim_start_matches('v').to_owned();
    if version.is_empty()
        || version.len() > 64
        || !version.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '+')
        })
    {
        return ManifestVersion {
            version: None,
            problem: Some("release-manifest.json has an invalid version field.".into()),
        };
    }
    ManifestVersion {
        version: Some(version),
        problem: None,
    }
}

/// Build the exact command LMB expects. Execution belongs to the desktop shell.
pub fn launch_plan(root: &Path) -> Result<LaunchPlan, SobiaError> {
    let launcher = root.join(LAUNCHER_FILE);
    if !launcher.is_file() {
        return Err(SobiaError::LauncherMissing { path: launcher });
    }
    if !root.is_dir() {
        return Err(SobiaError::LaunchUnavailable {
            reason: "The selected LMB folder no longer exists.".into(),
        });
    }
    if !root.join(CONFIG_FILE).is_file() {
        return Err(SobiaError::LaunchUnavailable {
            reason: format!("{CONFIG_FILE} is missing. Start LMB once before launching."),
        });
    }
    Ok(LaunchPlan {
        program: launcher.to_string_lossy().into_owned(),
        args: vec!["--play".into()],
        cwd: root.to_string_lossy().into_owned(),
        hidden: true,
    })
}
