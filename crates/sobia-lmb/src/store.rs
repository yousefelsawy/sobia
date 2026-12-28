use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use larp_settings_core::presets::{self, BUILTIN_PRESETS, Preset};
use larp_settings_core::registry::{Kind, PresetScope, RAW_BLOCK_REGISTRY, REGISTRY, Surface};
use larp_settings_core::toml::{LmbDoc, LmbValue};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::catalog::{
    FieldRef, HdrField, baseline_info, build_pages, field_for_path, lmb_to_json, normalize_input,
    settings_fingerprint, storage_value,
};
use crate::discover::{CONFIG_FILE, inspect_install};
use crate::document::EditableDocument;
use crate::error::SobiaError;
use crate::model::{
    InstallInfo, NoticeView, ProfileExport, ProfileImportPreview, SettingChange, SettingsSnapshot,
};

pub const MAX_CONFIG_BYTES: u64 = 4 << 20;
pub const LOCK_FILE: &str = ".launcher-start.lock";
/// LMB's live-game owner marker. A running game can write back settings on
/// exit without holding the launcher start lock, so its mere presence makes
/// edits unsafe. A stale marker after a crash is deliberately fail-closed.
pub const RUNNING_MARKER_FILE: &str = "lmb.toml.running";
const BACKUP_RETENTION: usize = 40;

pub fn load_snapshot(root: &Path) -> Result<SettingsSnapshot, SobiaError> {
    let install = inspect_install(root);
    let bytes = read_config(root)?;
    let text = decode_utf8(&bytes)?;
    let locked = lock_is_held(root) || root.join(RUNNING_MARKER_FILE).exists();
    Ok(build_snapshot(install, &text, &bytes, locked))
}

/// Apply all changes atomically or none of them.
///
/// `expected_revision` must be the revision returned by the last snapshot.
/// The caller owns the UI flow; this function owns lock, validation, backup,
/// replace, and read-back verification.
pub fn apply_changes(
    root: &Path,
    expected_revision: &str,
    changes: &[SettingChange],
    backup_root: &Path,
) -> Result<SettingsSnapshot, SobiaError> {
    if changes.is_empty() {
        return Err(SobiaError::NoChanges);
    }

    let install = inspect_install(root);
    if !install.supported {
        return Err(SobiaError::ReadOnly {
            reason: install
                .read_only_reason
                .unwrap_or_else(|| "this installation is not supported for editing".into()),
        });
    }

    let lock_path = root.join(LOCK_FILE);
    let lock = acquire_lock(&lock_path)?;
    let original = read_config(root)?;
    reject_if_stale(expected_revision, &original)?;
    let original_text = decode_utf8(&original)?;

    let (_, issues) = LmbDoc::parse_with_issues(&original_text);
    if let Some(issue) = issues.first() {
        return Err(SobiaError::DocumentNotEditable {
            reason: format!(
                "LMB's parser reported '{}' on line {}.",
                issue.message, issue.line
            ),
        });
    }
    let mut document = EditableDocument::parse(&original_text).map_err(|error| {
        SobiaError::DocumentNotEditable {
            reason: format!("strict TOML parsing failed: {error}"),
        }
    })?;

    let mut seen: BTreeSet<[String; 2]> = BTreeSet::new();
    for change in changes {
        let field = field_for_path(&change.path).ok_or_else(|| SobiaError::UnknownSetting {
            setting: change.path.join("."),
        })?;
        if !seen.insert(field.path()) {
            return Err(SobiaError::DuplicateChange {
                setting: field.id(),
            });
        }
        let [section, key] = field.path();
        if let Some(value) = &change.value {
            let normalized =
                normalize_input(field, value).map_err(|message| SobiaError::InvalidValue {
                    setting: field.id(),
                    message,
                })?;
            let stored =
                storage_value(field, &normalized).map_err(|message| SobiaError::InvalidValue {
                    setting: field.id(),
                    message,
                })?;
            if matches!(field, FieldRef::Hdr(_)) {
                // A manually written lowercase override is still valid in
                // LMB. Fold it into the canonical key before writing so no
                // conflicting duplicate is left behind.
                document.canonicalize_key(&section, &key).map_err(|error| {
                    SobiaError::DocumentNotEditable {
                        reason: error.to_string(),
                    }
                })?;
            }
            document.set(&section, &key, &stored).map_err(|error| {
                SobiaError::DocumentNotEditable {
                    reason: error.to_string(),
                }
            })?;
        } else {
            let result = if matches!(field, FieldRef::Hdr(_)) {
                document.remove_key_ignoring_case(&section, &key)
            } else {
                document.remove(&section, &key)
            };
            result.map_err(|error| SobiaError::DocumentNotEditable {
                reason: error.to_string(),
            })?;
        }
    }

    persist_document(
        root,
        backup_root,
        install,
        &original,
        &original_text,
        expected_revision,
        &document,
        lock,
    )
}

#[allow(clippy::too_many_arguments)]
fn persist_document(
    root: &Path,
    backup_root: &Path,
    install: InstallInfo,
    original: &[u8],
    original_text: &str,
    expected_revision: &str,
    document: &EditableDocument,
    lock: File,
) -> Result<SettingsSnapshot, SobiaError> {
    let next_text = document.render();
    if next_text == original_text {
        let snapshot = build_snapshot(install, original_text, original, false);
        drop(lock);
        return Ok(snapshot);
    }
    verify_with_lmb(&next_text)?;
    let next_bytes = next_text.as_bytes();
    let next_revision = sha256_hex(next_bytes);

    write_backup(backup_root, root, original, expected_revision)?;
    replace_file_atomically(&root.join(CONFIG_FILE), next_bytes)?;

    let config_path = root.join(CONFIG_FILE);
    let verification = match fs::read(&config_path) {
        Ok(actual) if actual == next_bytes && sha256_hex(&actual) == next_revision => Ok(()),
        Ok(_) => Err("the bytes read after replacement did not match".to_owned()),
        Err(error) => Err(format!(
            "the file was replaced but could not be read back for verification: {error}"
        )),
    };
    if let Err(reason) = verification {
        // A failed read does not prove the replacement is sound. Restore the
        // original bytes just as for a content mismatch before reporting.
        let restored = replace_file_atomically(&config_path, original);
        drop(lock);
        return Err(match restored {
            Ok(()) => SobiaError::WriteVerificationFailed { reason },
            Err(error) => SobiaError::AtomicReplaceFailed {
                reason: format!(
                    "read-back verification failed ({reason}) and automatic restore also failed: {error}; backup is in {}",
                    backup_root.display()
                ),
            },
        });
    }

    let snapshot = build_snapshot(install, &next_text, next_bytes, false);
    drop(lock);
    Ok(snapshot)
}

/// Remove the three startup overrides managed by Sobia's HDR panel.
pub fn reset_hdr_overrides(
    root: &Path,
    expected_revision: &str,
    backup_root: &Path,
) -> Result<SettingsSnapshot, SobiaError> {
    let changes: Vec<SettingChange> = HdrField::ALL
        .into_iter()
        .map(|field| SettingChange {
            path: vec!["overrides".into(), field.override_key().into()],
            value: None,
        })
        .collect();
    apply_changes(root, expected_revision, &changes, backup_root)
}

/// Set or remove the external runtime loader used by the DLC compatibility fix.
///
/// This is deliberately a dedicated transaction rather than a generic override
/// editor: only `[overrides] LARP_RUNTIME_DLL` is accepted, its value must be
/// an absolute DLL path, and every write keeps the same strict TOML, lock,
/// backup, atomic-replace and read-back guarantees as ordinary settings.
pub fn apply_runtime_dll_override(
    root: &Path,
    expected_revision: &str,
    dll_path: Option<&str>,
    backup_root: &Path,
) -> Result<SettingsSnapshot, SobiaError> {
    let install = inspect_install(root);
    if !install.supported {
        return Err(SobiaError::ReadOnly {
            reason: install
                .read_only_reason
                .unwrap_or_else(|| "this installation is not supported for editing".into()),
        });
    }
    let key = "LARP_RUNTIME_DLL";
    let normalized = match dll_path {
        Some(raw) => {
            let candidate = raw.trim();
            if candidate.is_empty()
                || candidate.len() > 1024
                || candidate.chars().any(char::is_control)
                || !Path::new(candidate).is_absolute()
                || !candidate.to_ascii_lowercase().ends_with(".dll")
            {
                return Err(SobiaError::InvalidValue {
                    setting: format!("overrides.{key}"),
                    message: "LARP_RUNTIME_DLL must be an absolute path to a .dll file without control characters.".into(),
                });
            }
            // LMB accepts forward slashes; using them also avoids TOML escape
            // ambiguity for users who inspect the lossless file by hand.
            Some(candidate.replace('\\', "/"))
        }
        None => None,
    };

    let lock_path = root.join(LOCK_FILE);
    let lock = acquire_lock(&lock_path)?;
    let original = read_config(root)?;
    reject_if_stale(expected_revision, &original)?;
    let original_text = decode_utf8(&original)?;
    let (_, issues) = LmbDoc::parse_with_issues(&original_text);
    if let Some(issue) = issues.first() {
        return Err(SobiaError::DocumentNotEditable {
            reason: format!(
                "LMB's parser reported '{}' on line {}.",
                issue.message, issue.line
            ),
        });
    }
    let mut document = EditableDocument::parse(&original_text).map_err(|error| {
        SobiaError::DocumentNotEditable {
            reason: format!("strict TOML parsing failed: {error}"),
        }
    })?;
    match normalized {
        Some(path) => {
            document
                .canonicalize_key("overrides", key)
                .map_err(|error| SobiaError::DocumentNotEditable {
                    reason: error.to_string(),
                })?;
            document
                .set("overrides", key, &serde_json::Value::String(path))
                .map_err(|error| SobiaError::DocumentNotEditable {
                    reason: error.to_string(),
                })?;
        }
        None => {
            document
                .remove_key_ignoring_case("overrides", key)
                .map_err(|error| SobiaError::DocumentNotEditable {
                    reason: error.to_string(),
                })?;
        }
    }
    persist_document(
        root,
        backup_root,
        install,
        &original,
        &original_text,
        expected_revision,
        &document,
        lock,
    )
}

/// Read the external runtime-loader override, if present, without writing.
#[must_use]
pub fn runtime_dll_override(root: &Path) -> Option<String> {
    let bytes = read_config(root).ok()?;
    let text = decode_utf8(&bytes).ok()?;
    let document = LmbDoc::parse(&text);
    document
        .section("overrides")
        .filter(|(key, _)| key.trim().eq_ignore_ascii_case("LARP_RUNTIME_DLL"))
        .filter_map(|(_, value)| value.as_str().map(str::to_owned))
        .last()
}

pub const MAX_PROFILE_BYTES: usize = 2 << 20;

fn profile_error(error: &presets::PresetError) -> SobiaError {
    SobiaError::InvalidProfile {
        reason: error.to_string(),
    }
}

fn sanitized_profile_name(raw: &str) -> String {
    let name: String = raw
        .trim()
        .chars()
        .filter(|character| !character.is_control() && !matches!(character, '/' | '\\' | ':'))
        .take(80)
        .collect();
    if name.trim().is_empty() {
        "Imported preset".into()
    } else {
        name
    }
}

/// Validate a portable LMB profile and summarize it without touching settings.
pub fn preview_imported_profile(contents: &str) -> Result<ProfileImportPreview, SobiaError> {
    if contents.len() > MAX_PROFILE_BYTES {
        return Err(SobiaError::InvalidProfile {
            reason: format!("the profile is larger than {MAX_PROFILE_BYTES} bytes."),
        });
    }
    let imported = presets::import_preset(contents).map_err(|error| profile_error(&error))?;
    let setting_count = REGISTRY
        .iter()
        .filter(|def| imported.preset.settings.get(def.section, def.key).is_some())
        .count()
        + RAW_BLOCK_REGISTRY
            .iter()
            .filter(|def| imported.preset.settings.get("raw_block", def.key).is_some())
            .count();
    Ok(ProfileImportPreview {
        name: sanitized_profile_name(&imported.preset.name),
        setting_count,
        stripped_keys: imported.stripped_keys,
    })
}

fn profile_stored_value(field: FieldRef, value: &LmbValue) -> Result<Value, SobiaError> {
    let normalized = normalize_input(field, &lmb_to_json(value)).map_err(|message| {
        SobiaError::InvalidProfile {
            reason: format!("{}: {message}", field.id()),
        }
    })?;
    storage_value(field, &normalized).map_err(|message| SobiaError::InvalidProfile {
        reason: format!("{}: {message}", field.id()),
    })
}

fn imported_portable_definition(def: &larp_settings_core::registry::SettingDef) -> bool {
    (def.surface == Surface::Both || def.preset_scope == PresetScope::Quality)
        && def.kind != Kind::Text
        && !matches!(def.key, "card_budget" | "profile")
}

fn profile_operations(
    preset: &Preset,
    imported: bool,
) -> Result<Vec<(FieldRef, Option<Value>)>, SobiaError> {
    let mut operations = Vec::new();
    for def in REGISTRY {
        let explicit = preset.settings.get(def.section, def.key);
        if imported {
            // Imports overlay only the portable entries actually present in
            // the validated file. That allowlist also covers some personal
            // display/HDR, controls and HUD settings.
            if !imported_portable_definition(def) {
                continue;
            }
            let Some(value) = explicit else {
                continue;
            };
            let field = FieldRef::Registry(def);
            operations.push((field, Some(profile_stored_value(field, value)?)));
            continue;
        }
        if def.preset_scope != PresetScope::Quality || !preset.decides(def.section, def.key) {
            continue;
        }
        let field = FieldRef::Registry(def);
        let stored = explicit
            .map(|value| profile_stored_value(field, value))
            .transpose()?;
        operations.push((field, stored));
    }
    for def in RAW_BLOCK_REGISTRY {
        let explicit = preset.settings.get("raw_block", def.key);
        if imported {
            let Some(value) = explicit else {
                continue;
            };
            let field = FieldRef::Raw(def);
            operations.push((field, Some(profile_stored_value(field, value)?)));
        } else {
            if !preset.decides("raw_block", def.key) {
                continue;
            }
            let field = FieldRef::Raw(def);
            let stored = explicit
                .map(|value| profile_stored_value(field, value))
                .transpose()?;
            operations.push((field, stored));
        }
    }
    Ok(operations)
}

fn document_edit_error(error: &crate::document::EditError) -> SobiaError {
    SobiaError::DocumentNotEditable {
        reason: error.to_string(),
    }
}

fn apply_profile_preset(
    root: &Path,
    expected_revision: &str,
    preset: &Preset,
    backup_root: &Path,
    imported: bool,
) -> Result<SettingsSnapshot, SobiaError> {
    let install = inspect_install(root);
    if !install.supported {
        return Err(SobiaError::ReadOnly {
            reason: install
                .read_only_reason
                .unwrap_or_else(|| "this installation is not supported for editing".into()),
        });
    }
    let lock = acquire_lock(&root.join(LOCK_FILE))?;
    let original = read_config(root)?;
    reject_if_stale(expected_revision, &original)?;
    let original_text = decode_utf8(&original)?;
    let (_, issues) = LmbDoc::parse_with_issues(&original_text);
    if let Some(issue) = issues.first() {
        return Err(SobiaError::DocumentNotEditable {
            reason: format!(
                "LMB's parser reported '{}' on line {}.",
                issue.message, issue.line
            ),
        });
    }
    let mut document = EditableDocument::parse(&original_text).map_err(|error| {
        SobiaError::DocumentNotEditable {
            reason: format!("strict TOML parsing failed: {error}"),
        }
    })?;
    if !imported
        && RAW_BLOCK_REGISTRY
            .iter()
            .any(|def| preset.decides("raw_block", def.key))
    {
        // Upstream owns the whole raw table for built-in presets, including
        // unrecognised keys. Clearing it first matches that ownership; known
        // values are then stamped/removed by the operations below.
        for key in document
            .section_keys("raw_block")
            .map_err(|error| document_edit_error(&error))?
        {
            document
                .remove("raw_block", &key)
                .map_err(|error| document_edit_error(&error))?;
        }
    }
    for (field, stored) in profile_operations(preset, imported)? {
        let [section, key] = field.path();
        if let Some(stored) = stored {
            document
                .set(&section, &key, &stored)
                .map_err(|error| document_edit_error(&error))?;
        } else {
            document
                .remove(&section, &key)
                .map_err(|error| document_edit_error(&error))?;
        }
    }
    if !imported && let Some(LmbValue::Str(console)) = preset.settings.get("meta", "console") {
        document
            .set("meta", "console", &Value::String(console.clone()))
            .map_err(|error| document_edit_error(&error))?;
    }
    let intermediate = document.render();
    let (parsed, issues) = LmbDoc::parse_with_issues(&intermediate);
    if let Some(issue) = issues.first() {
        return Err(SobiaError::InvalidProfile {
            reason: format!(
                "applying the profile produced '{}' on line {}.",
                issue.message, issue.line
            ),
        });
    }
    if !imported {
        let detected = presets::detect_active_preset(&parsed, &BUILTIN_PRESETS[..]);
        if detected == "Custom" {
            document
                .remove("meta", "profile")
                .map_err(|error| document_edit_error(&error))?;
        } else {
            document
                .set("meta", "profile", &Value::String(detected.to_owned()))
                .map_err(|error| document_edit_error(&error))?;
        }
    }
    document
        .set(
            "meta",
            "launcher_preset",
            &Value::String(preset.name.clone()),
        )
        .map_err(|error| document_edit_error(&error))?;
    document
        .set(
            "meta",
            "launcher_preset_settings",
            &Value::String(settings_fingerprint(&parsed)),
        )
        .map_err(|error| document_edit_error(&error))?;
    persist_document(
        root,
        backup_root,
        install,
        &original,
        &original_text,
        expected_revision,
        &document,
        lock,
    )
}

pub fn apply_builtin_profile(
    root: &Path,
    expected_revision: &str,
    profile_id: &str,
    backup_root: &Path,
) -> Result<SettingsSnapshot, SobiaError> {
    let preset = BUILTIN_PRESETS
        .iter()
        .find(|preset| preset.name == profile_id)
        .ok_or_else(|| SobiaError::ProfileNotFound {
            profile: profile_id.to_owned(),
        })?;
    apply_profile_preset(root, expected_revision, preset, backup_root, false)
}

pub fn apply_imported_profile(
    root: &Path,
    expected_revision: &str,
    contents: &str,
    backup_root: &Path,
) -> Result<SettingsSnapshot, SobiaError> {
    if contents.len() > MAX_PROFILE_BYTES {
        return Err(SobiaError::InvalidProfile {
            reason: format!("the profile is larger than {MAX_PROFILE_BYTES} bytes."),
        });
    }
    let imported = presets::import_preset(contents).map_err(|error| profile_error(&error))?;
    let mut preset = imported.preset;
    preset.name = sanitized_profile_name(&preset.name);
    apply_profile_preset(root, expected_revision, &preset, backup_root, true)
}

pub fn export_profile(root: &Path) -> Result<ProfileExport, SobiaError> {
    let install = inspect_install(root);
    if !install.supported {
        return Err(SobiaError::ReadOnly {
            reason: install
                .read_only_reason
                .unwrap_or_else(|| "this installation is not supported for exporting".into()),
        });
    }
    let original = read_config(root)?;
    let text = decode_utf8(&original)?;
    let (document, issues) = LmbDoc::parse_with_issues(&text);
    if let Some(issue) = issues.first() {
        return Err(SobiaError::DocumentNotEditable {
            reason: format!(
                "LMB's parser reported '{}' on line {}.",
                issue.message, issue.line
            ),
        });
    }
    let base = document
        .get("meta", "launcher_preset")
        .and_then(LmbValue::as_str)
        .unwrap_or("Modified");
    let raw_name = if base.to_ascii_lowercase().contains("modified") {
        base.to_owned()
    } else {
        format!("{base} modified")
    };
    let name = sanitized_profile_name(&raw_name);
    let contents = presets::export_preset(&document, &name);
    let slug = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() {
        "sobia-profile".into()
    } else {
        slug.chars().take(60).collect::<String>()
    };
    Ok(ProfileExport {
        suggested_file_name: format!("{slug}.toml"),
        contents,
    })
}

fn build_snapshot(
    install: InstallInfo,
    text: &str,
    bytes: &[u8],
    locked: bool,
) -> SettingsSnapshot {
    let (document, issues) = LmbDoc::parse_with_issues(text);
    let strict_parse = EditableDocument::parse(text);
    let strict_error = strict_parse.as_ref().err().cloned();
    let revision = sha256_hex(bytes);

    let mut read_only_reason = install.read_only_reason.clone();
    if read_only_reason.is_none()
        && let Some(issue) = issues.first()
    {
        read_only_reason = Some(format!(
            "LMB's parser reported '{}' on line {}.",
            issue.message, issue.line
        ));
    }
    if read_only_reason.is_none()
        && let Some(error) = &strict_error
    {
        read_only_reason = Some(format!(
            "lmb.toml uses syntax Sobia will not rewrite automatically ({error}). It can still be viewed safely, and LMB's tolerant parser remains available."
        ));
    }
    let editable = install.supported && read_only_reason.is_none();
    let (pages, hdr, changed_count, baseline) = build_pages(&document, editable);

    let mut notices = Vec::new();
    if let Some(reason) = &read_only_reason {
        notices.push(NoticeView {
            id: "read-only-install".into(),
            severity: "warning".into(),
            title: if install.is_lmb {
                "Settings are read-only".into()
            } else {
                "LMB was not found in this folder".into()
            },
            message: reason.clone(),
        });
    }
    if install.supported && !issues.is_empty() && strict_error.is_none() {
        notices.push(NoticeView {
            id: "lint-warning".into(),
            severity: "warning".into(),
            title: "Some saved lines were not understood".into(),
            message: "Sobia can display the rest of the file, but it will not rewrite it while LMB's parser reports errors.".into(),
        });
    }
    if locked {
        notices.push(NoticeView {
            id: "lmb-lock".into(),
            severity: "info".into(),
            title: "LMB is using its settings".into(),
            message: "Another LMB launch or save holds the installation lock. Editing is temporarily blocked; reload once the game has exited.".into(),
        });
    }

    SettingsSnapshot {
        install,
        revision,
        editable,
        read_only_reason,
        locked,
        baseline,
        pages,
        changed_count,
        hdr,
        notices,
    }
}

fn verify_with_lmb(text: &str) -> Result<(), SobiaError> {
    let (document, issues) = LmbDoc::parse_with_issues(text);
    if let Some(issue) = issues.first() {
        return Err(SobiaError::DocumentNotEditable {
            reason: format!(
                "the edited document did not pass LMB's parser: '{}' on line {}.",
                issue.message, issue.line
            ),
        });
    }
    let _ = document;
    EditableDocument::parse(text).map_err(|error| SobiaError::DocumentNotEditable {
        reason: format!("the edited document is not strict TOML: {error}"),
    })?;
    Ok(())
}

fn read_config(root: &Path) -> Result<Vec<u8>, SobiaError> {
    let path = root.join(CONFIG_FILE);
    if !root.is_dir() {
        return Err(SobiaError::NotAnLmbInstall {
            reason: "the selected folder does not exist.".into(),
        });
    }
    if !path.is_file() {
        return Err(SobiaError::ConfigMissing { path });
    }
    let file = File::open(&path).map_err(|source| SobiaError::Read {
        path: path.clone(),
        source,
    })?;
    let metadata = file.metadata().map_err(|source| SobiaError::Read {
        path: path.clone(),
        source,
    })?;
    if metadata.len() > MAX_CONFIG_BYTES {
        return Err(SobiaError::ConfigTooLarge {
            limit: MAX_CONFIG_BYTES,
        });
    }
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or(usize::MAX));
    file.take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| SobiaError::Read {
            path: path.clone(),
            source,
        })?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Err(SobiaError::ConfigTooLarge {
            limit: MAX_CONFIG_BYTES,
        });
    }
    Ok(bytes)
}

fn decode_utf8(bytes: &[u8]) -> Result<String, SobiaError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| SobiaError::ConfigNotUtf8)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

fn reject_if_stale(expected: &str, current: &[u8]) -> Result<(), SobiaError> {
    let actual = sha256_hex(current);
    if expected.eq_ignore_ascii_case(&actual) {
        Ok(())
    } else {
        Err(SobiaError::StaleRevision {
            expected: expected.to_owned(),
            actual,
        })
    }
}

fn acquire_lock(path: &Path) -> Result<File, SobiaError> {
    if path
        .parent()
        .is_some_and(|root| root.join(RUNNING_MARKER_FILE).exists())
    {
        return Err(SobiaError::Locked);
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|source| SobiaError::Write {
            path: path.to_path_buf(),
            source,
        })?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(SobiaError::Locked),
        Err(std::fs::TryLockError::Error(source)) => Err(SobiaError::Write {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn lock_is_held(root: &Path) -> bool {
    let path = root.join(LOCK_FILE);
    let Ok(file) = OpenOptions::new().read(true).write(true).open(path) else {
        return false;
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(std::fs::TryLockError::WouldBlock | std::fs::TryLockError::Error(_)) => true,
    }
}

fn write_backup(
    backup_root: &Path,
    root: &Path,
    original: &[u8],
    revision: &str,
) -> Result<PathBuf, SobiaError> {
    fs::create_dir_all(backup_root).map_err(|source| SobiaError::Write {
        path: backup_root.to_path_buf(),
        source,
    })?;
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let root_digest = sha256_hex(canonical.to_string_lossy().as_bytes());
    let prefix = format!("lmb-{}-", &root_digest[..12]);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    for attempt in 0..100u32 {
        let name = format!(
            "{prefix}{millis:013}-{attempt:02}-{}.toml",
            &revision[..revision.len().min(12)]
        );
        let path = backup_root.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(original)
                    .and_then(|()| file.sync_all())
                    .map_err(|source| SobiaError::Write {
                        path: path.clone(),
                        source,
                    })?;
                prune_backups(backup_root, &prefix);
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(source) => {
                return Err(SobiaError::Write {
                    path: path.clone(),
                    source,
                });
            }
        }
    }
    Err(SobiaError::Write {
        path: backup_root.to_path_buf(),
        source: io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate a backup filename",
        ),
    })
}

fn prune_backups(directory: &Path, prefix: &str) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with(prefix)
                            && std::path::Path::new(name)
                                .extension()
                                .is_some_and(|extension| extension.eq_ignore_ascii_case("toml"))
                    })
        })
        .collect();
    files.sort();
    if files.len() <= BACKUP_RETENTION {
        return;
    }
    for path in files.iter().take(files.len() - BACKUP_RETENTION) {
        let _ = fs::remove_file(path);
    }
}

fn replace_file_atomically(path: &Path, bytes: &[u8]) -> Result<(), SobiaError> {
    let parent = path
        .parent()
        .ok_or_else(|| SobiaError::AtomicReplaceFailed {
            reason: "lmb.toml has no parent directory".into(),
        })?;
    let permissions = fs::metadata(path)
        .map_err(|source| SobiaError::Read {
            path: path.to_path_buf(),
            source,
        })?
        .permissions();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = parent.join(format!(
        ".lmb.toml.sobia-{}-{nonce}.tmp",
        std::process::id()
    ));
    let result = (|| -> Result<(), SobiaError> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|source| SobiaError::Write {
                path: temp.clone(),
                source,
            })?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|source| SobiaError::Write {
                path: temp.clone(),
                source,
            })?;
        drop(file);
        let _ = fs::set_permissions(&temp, permissions);
        fs::rename(&temp, path).map_err(|error| SobiaError::AtomicReplaceFailed {
            reason: error.to_string(),
        })
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Build a small read-only metadata check for callers that need the current baseline
/// without applying settings. It is deliberately not a write path.
pub fn describe_baseline(root: &Path) -> Result<crate::model::BaselineInfo, SobiaError> {
    let bytes = read_config(root)?;
    let text = decode_utf8(&bytes)?;
    let (document, _) = LmbDoc::parse_with_issues(&text);
    Ok(baseline_info(&document))
}
