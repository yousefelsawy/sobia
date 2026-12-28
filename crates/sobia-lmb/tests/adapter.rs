use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use serde_json::{Value, json};
use sobia_lmb::{
    SUPPORTED_LMB_VERSION, SettingChange, SettingKind, SettingView, SettingsSnapshot, SobiaError,
    apply_builtin_profile, apply_changes, apply_imported_profile, apply_runtime_dll_override,
    export_profile, inspect_install, load_snapshot, preview_imported_profile, reset_hdr_overrides,
    runtime_dll_override,
};
use tempfile::TempDir;

const BASE_CONFIG: &str = r#"[meta]
launcher_preset = "ps5_pro"

[display]
hdr = true
hdr_peak_nits = 1532
hdr_tonemap = "psychov"

[graphics]
upscaler = "dlss"
upscaler_mode = "balanced"

[overrides]
LARP_HDR_PAPER_WHITE = "120"
"#;

fn fixture(config: &str, version: &str) -> TempDir {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("release-manifest.json"),
        serde_json::to_vec(&json!({ "version": version })).unwrap(),
    )
    .unwrap();
    fs::write(directory.path().join("larp-launcher.exe"), b"MZ-test-stub").unwrap();
    fs::write(directory.path().join("lmb.toml"), config).unwrap();
    directory
}

fn backups(directory: &TempDir) -> PathBuf {
    directory.path().join("sobia-app-data").join("backups")
}

fn change(path: &[&str], value: Value) -> SettingChange {
    SettingChange {
        path: path.iter().map(|part| (*part).to_owned()).collect(),
        value: Some(value),
    }
}

fn remove(path: &[&str]) -> SettingChange {
    SettingChange {
        path: path.iter().map(|part| (*part).to_owned()).collect(),
        value: None,
    }
}

fn hdr_change(field: &str, value: Value) -> SettingChange {
    let key = match field {
        "hud-paper-white" => "LARP_HDR_PAPER_WHITE",
        "scene-paper-white" => "LARP_HDR_GAME_NITS",
        "black-floor" => "LARP_HDR_FLARE",
        other => panic!("unknown HDR field {other}"),
    };
    change(&["overrides", key], value)
}

#[test]
fn runtime_dll_override_is_absolute_lossless_and_removable_only_through_its_transaction() {
    let directory = fixture(
        "# keep this comment\n[meta]\nprofile = \"custom\"\n\n[overrides]\nLARP_HDR_PAPER_WHITE = \"120\"\n\n[raw_block]\nmirror_quality = \"high\"\n",
        SUPPORTED_LMB_VERSION,
    );
    let snapshot = load_snapshot(directory.path()).unwrap();
    assert_eq!(runtime_dll_override(directory.path()), None);

    for invalid in [
        "relative/larp_runtime.dll",
        "C:\\LMB-DLC\\not-a-dll.txt",
        "C:/bad\nnewline.dll",
        "",
    ] {
        let error = apply_runtime_dll_override(
            directory.path(),
            &snapshot.revision,
            Some(invalid),
            &backups(&directory),
        )
        .unwrap_err();
        assert!(matches!(error, SobiaError::InvalidValue { .. }));
    }

    let updated = apply_runtime_dll_override(
        directory.path(),
        &snapshot.revision,
        Some(" C:\\LMB-DLC\\larp_runtime.dll "),
        &backups(&directory),
    )
    .unwrap();
    assert_eq!(
        runtime_dll_override(directory.path()).as_deref(),
        Some("C:/LMB-DLC/larp_runtime.dll")
    );
    assert_ne!(updated.revision, snapshot.revision);
    let text = fs::read_to_string(directory.path().join("lmb.toml")).unwrap();
    assert!(text.starts_with("# keep this comment\n"));
    assert!(text.contains("LARP_HDR_PAPER_WHITE = \"120\""));
    assert!(text.contains("mirror_quality = \"high\""));
    assert!(text.contains("LARP_RUNTIME_DLL = \"C:/LMB-DLC/larp_runtime.dll\""));

    let stale = apply_runtime_dll_override(
        directory.path(),
        &snapshot.revision,
        None,
        &backups(&directory),
    );
    assert!(matches!(stale, Err(SobiaError::StaleRevision { .. })));
    let removed = apply_runtime_dll_override(
        directory.path(),
        &updated.revision,
        None,
        &backups(&directory),
    )
    .unwrap();
    assert_eq!(runtime_dll_override(directory.path()), None);
    assert!(
        !fs::read_to_string(directory.path().join("lmb.toml"))
            .unwrap()
            .contains("LARP_RUNTIME_DLL")
    );
    assert_ne!(removed.revision, updated.revision);
    assert!(fs::read_dir(backups(&directory)).unwrap().next().is_some());
}

#[test]
fn live_game_running_marker_blocks_reads_as_locked_and_every_write() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let snapshot = load_snapshot(directory.path()).unwrap();
    let marker = directory.path().join("lmb.toml.running");
    fs::write(
        &marker,
        "pid = 123\nstarted_unix = 1700000000\nimage_hint = larp.exe\n",
    )
    .unwrap();

    let locked = load_snapshot(directory.path()).unwrap();
    assert!(
        locked.locked,
        "a running game owns lmb.toml even without the start lock"
    );
    let error = apply_changes(
        directory.path(),
        &snapshot.revision,
        &[hdr_change("scene-paper-white", json!(203))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(error, SobiaError::Locked));
    let error = apply_runtime_dll_override(
        directory.path(),
        &snapshot.revision,
        Some("C:/LMB-DLC/larp_runtime.dll"),
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(error, SobiaError::Locked));
    assert_eq!(
        fs::read_to_string(directory.path().join("lmb.toml")).unwrap(),
        BASE_CONFIG
    );

    fs::remove_file(marker).unwrap();
    assert!(!load_snapshot(directory.path()).unwrap().locked);
    apply_changes(
        directory.path(),
        &snapshot.revision,
        &[hdr_change("scene-paper-white", json!(203))],
        &backups(&directory),
    )
    .expect("write resumes after marker removal");
}

fn setting<'a>(snapshot: &'a SettingsSnapshot, id: &str) -> &'a SettingView {
    snapshot
        .pages
        .iter()
        .flat_map(|page| &page.sections)
        .flat_map(|section| &section.settings)
        .find(|setting| setting.id == id)
        .unwrap_or_else(|| panic!("missing setting {id}"))
}

fn read_config(directory: &TempDir) -> String {
    fs::read_to_string(directory.path().join("lmb.toml")).unwrap()
}

#[test]
fn discovers_the_verified_install_contract() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let info = inspect_install(directory.path());
    assert!(info.is_lmb);
    assert!(info.supported);
    assert_eq!(info.version.as_deref(), Some("0.9.1"));
    assert_eq!(info.supported_contract, "0.9.1");
    assert_eq!(info.read_only_reason, None);
}

#[test]
fn builds_readable_pages_an_honest_baseline_and_the_hdr_split() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let snapshot = load_snapshot(directory.path()).unwrap();

    assert!(snapshot.editable);
    assert!(!snapshot.locked);
    assert_eq!(snapshot.baseline.preset_id.as_deref(), Some("ps5_pro"));
    assert!(snapshot.baseline.summary.contains("PS5 Pro"));
    assert_eq!(
        snapshot
            .pages
            .iter()
            .map(|page| page.id.as_str())
            .collect::<Vec<_>>(),
        [
            "graphics", "display", "controls", "hud", "launch", "advanced"
        ]
    );
    assert!(snapshot.changed_count > 0);
    assert_eq!(
        snapshot.changed_count,
        snapshot
            .pages
            .iter()
            .flat_map(|page| &page.sections)
            .flat_map(|section| &section.settings)
            .filter(|setting| setting.modified)
            .count()
    );

    let hud = setting(&snapshot, "hdr.hud-paper-white");
    let scene = setting(&snapshot, "hdr.scene-paper-white");
    let floor = setting(&snapshot, "hdr.black-floor");
    assert_eq!(hud.value, json!(120));
    assert_eq!(hud.baseline, json!(150));
    assert_eq!(hud.kind, SettingKind::Integer);
    assert_eq!(hud.unit.as_deref(), Some("nits"));
    assert!(hud.modified);
    assert_eq!(scene.value, json!(203));
    assert!(!scene.modified);
    assert_eq!(floor.value, json!(0.0));
    assert!(!floor.modified);

    let hdr = &snapshot.hdr;
    assert!(hdr.enabled);
    assert_eq!(hdr.tonemap, "psychov");
    assert_eq!(hdr.peak_nits, 1532);
    assert_eq!(hdr.hud_paper_white, 120);
    assert_eq!(hdr.scene_paper_white, 203);
    assert_eq!(hdr.black_floor, 0.0);
    assert!(hdr.hud_overridden);
    assert!(!hdr.scene_overridden);
    assert!(!hdr.black_floor_overridden);
    assert!(hdr.overrides_active);
    assert!(hdr.notes.iter().any(|note| note.contains("120")));

    // The coupled live field is deliberately not exposed as an editable row.
    let all_ids: Vec<&str> = snapshot
        .pages
        .iter()
        .flat_map(|page| &page.sections)
        .flat_map(|section| &section.settings)
        .map(|setting| setting.id.as_str())
        .collect();
    assert!(!all_ids.contains(&"display.hdr_paper_white"));
    assert!(!all_ids.contains(&"meta.profile"));
}

#[test]
fn apply_preserves_comments_unknowns_line_endings_and_backs_up_the_original() {
    let original = "# hand-edited note\r\n[display]\r\nhdr = true # keep this comment\r\n\r\n[future]\r\nkeep = 'yes'\r\n";
    let directory = fixture(original, SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();

    let after = apply_changes(
        directory.path(),
        &before.revision,
        &[change(&["display", "hdr"], json!(false))],
        &backups(&directory),
    )
    .unwrap();

    let text = read_config(&directory);
    assert!(text.starts_with("# hand-edited note\r\n"));
    assert!(text.contains("hdr = false # keep this comment\r\n"));
    assert!(text.contains("[future]\r\nkeep = 'yes'\r\n"));
    assert!(!text.replace("\r\n", "").contains('\n'));
    assert!(after.editable);
    assert_ne!(after.revision, before.revision);
    assert_eq!(setting(&after, "display.hdr").value, json!(false));
    assert!(!setting(&after, "display.hdr").modified);

    let files: Vec<PathBuf> = fs::read_dir(backups(&directory))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    assert_eq!(fs::read_to_string(&files[0]).unwrap(), original);
}

#[test]
fn mixed_line_endings_are_read_only_and_never_rewritten() {
    let original = "[meta]\nlauncher_preset = \"ps5_pro\"\r\n[display]\r\nhdr = true\n";
    let directory = fixture(original, SUPPORTED_LMB_VERSION);
    let snapshot = load_snapshot(directory.path()).unwrap();
    assert!(!snapshot.editable);
    assert!(
        snapshot
            .read_only_reason
            .as_deref()
            .unwrap_or_default()
            .contains("mixed CRLF and LF")
    );
    let error = apply_changes(
        directory.path(),
        &snapshot.revision,
        &[change(&["display", "hdr"], json!(false))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(error, SobiaError::DocumentNotEditable { .. }));
    assert_eq!(read_config(&directory), original);
}

#[test]
fn revision_conflicts_and_bad_inputs_never_write() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();
    let original_bytes = fs::read(directory.path().join("lmb.toml")).unwrap();

    let stale = apply_changes(
        directory.path(),
        "0000000000000000000000000000000000000000000000000000000000000000",
        &[change(&["display", "hdr"], json!(false))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(stale, SobiaError::StaleRevision { .. }));

    let invalid = apply_changes(
        directory.path(),
        &before.revision,
        &[change(&["display", "hdr"], json!("yes"))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(invalid, SobiaError::InvalidValue { .. }));

    let unknown = apply_changes(
        directory.path(),
        &before.revision,
        &[change(&["meta", "secret"], json!("nope"))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(unknown, SobiaError::UnknownSetting { .. }));

    let duplicate = apply_changes(
        directory.path(),
        &before.revision,
        &[
            change(&["display", "hdr"], json!(false)),
            change(&["display", "hdr"], json!(true)),
        ],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(duplicate, SobiaError::DuplicateChange { .. }));

    assert!(matches!(
        apply_changes(
            directory.path(),
            &before.revision,
            &[],
            &backups(&directory)
        )
        .unwrap_err(),
        SobiaError::NoChanges
    ));
    assert_eq!(
        fs::read(directory.path().join("lmb.toml")).unwrap(),
        original_bytes
    );
    assert!(!backups(&directory).exists());
}

#[test]
fn changing_hud_or_scene_keeps_the_other_luminance_and_black_floor_untouched() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let first = load_snapshot(directory.path()).unwrap();
    assert_eq!(first.hdr.hud_paper_white, 120);
    assert_eq!(first.hdr.scene_paper_white, 203);

    let second = apply_changes(
        directory.path(),
        &first.revision,
        &[hdr_change("scene-paper-white", json!(185))],
        &backups(&directory),
    )
    .unwrap();
    assert_eq!(second.hdr.hud_paper_white, 120);
    assert_eq!(second.hdr.scene_paper_white, 185);
    assert_eq!(second.hdr.black_floor, 0.0);
    assert!(second.hdr.hud_overridden);
    assert!(second.hdr.scene_overridden);
    assert!(!second.hdr.black_floor_overridden);
    assert!(!read_config(&directory).contains("LARP_HDR_FLARE"));

    let third = apply_changes(
        directory.path(),
        &second.revision,
        &[hdr_change("hud-paper-white", json!(130))],
        &backups(&directory),
    )
    .unwrap();
    assert_eq!(third.hdr.hud_paper_white, 130);
    assert_eq!(third.hdr.scene_paper_white, 185);
    assert_eq!(third.hdr.black_floor, 0.0);

    let fourth = apply_changes(
        directory.path(),
        &third.revision,
        &[hdr_change("black-floor", json!(0.05))],
        &backups(&directory),
    )
    .unwrap();
    assert_eq!(fourth.hdr.black_floor, 0.05);
    assert_eq!(fourth.hdr.hud_paper_white, 130);
    assert_eq!(fourth.hdr.scene_paper_white, 185);

    let reset =
        reset_hdr_overrides(directory.path(), &fourth.revision, &backups(&directory)).unwrap();
    let text = read_config(&directory);
    assert!(!text.contains("LARP_HDR_PAPER_WHITE"));
    assert!(!text.contains("LARP_HDR_GAME_NITS"));
    assert!(!text.contains("LARP_HDR_FLARE"));
    assert_eq!(reset.hdr.hud_paper_white, 150);
    assert_eq!(reset.hdr.scene_paper_white, 203);
    assert_eq!(reset.hdr.black_floor, 0.0);
    assert!(!reset.hdr.overrides_active);
}

#[test]
fn hdr_fallbacks_follow_upstream_hud_and_scene_defaults_and_coupled_value() {
    let sparse = fixture("[display]\nhdr = true\n", SUPPORTED_LMB_VERSION);
    let snapshot = load_snapshot(sparse.path()).unwrap();
    let hud = setting(&snapshot, "hdr.hud-paper-white");
    let scene = setting(&snapshot, "hdr.scene-paper-white");
    assert_eq!(
        (hud.value.clone(), hud.baseline.clone()),
        (json!(150), json!(150))
    );
    assert_eq!(
        (scene.value.clone(), scene.baseline.clone()),
        (json!(203), json!(203))
    );
    assert!(!hud.modified);
    assert!(!scene.modified);
    assert_eq!(snapshot.hdr.hud_paper_white, 150);
    assert_eq!(snapshot.hdr.scene_paper_white, 203);
    assert!(
        snapshot
            .hdr
            .notes
            .iter()
            .any(|note| note.contains("HUD 150 nits and scene 203 nits"))
    );

    let coupled = fixture(
        "[display]\nhdr = true\nhdr_paper_white = 240\n",
        SUPPORTED_LMB_VERSION,
    );
    let snapshot = load_snapshot(coupled.path()).unwrap();
    let hud = setting(&snapshot, "hdr.hud-paper-white");
    let scene = setting(&snapshot, "hdr.scene-paper-white");
    assert_eq!(
        (hud.value.clone(), hud.baseline.clone()),
        (json!(240), json!(240))
    );
    assert_eq!(
        (scene.value.clone(), scene.baseline.clone()),
        (json!(240), json!(240))
    );
    assert!(!hud.modified);
    assert!(!scene.modified);
    assert_eq!(snapshot.hdr.coupled_paper_white, Some(240));
    assert!(
        snapshot
            .hdr
            .notes
            .iter()
            .any(|note| note.contains("coupled display.hdr_paper_white value of 240 nits"))
    );
}

#[test]
fn hdr_overrides_are_matched_case_insensitively_and_written_once() {
    let directory = fixture(
        "[display]\nhdr = true\n\n[overrides]\nlarp_hdr_paper_white = \"120\"\nLARP_HDR_GAME_NITS = \"190\"\n",
        SUPPORTED_LMB_VERSION,
    );
    let before = load_snapshot(directory.path()).unwrap();
    assert_eq!(before.hdr.hud_paper_white, 120);
    assert_eq!(before.hdr.scene_paper_white, 190);
    assert!(before.hdr.hud_overridden);
    assert!(before.hdr.scene_overridden);
    assert_eq!(setting(&before, "hdr.hud-paper-white").value, json!(120));
    assert_eq!(setting(&before, "hdr.scene-paper-white").value, json!(190));

    // Adding a lowercase duplicate must not create a second active spelling.
    let duplicate = apply_changes(
        directory.path(),
        &before.revision,
        &[
            hdr_change("hud-paper-white", json!(130)),
            change(&["overrides", "larp_hdr_paper_white"], json!("115")),
        ],
        &backups(&directory),
    );
    assert!(matches!(duplicate, Err(SobiaError::DuplicateChange { .. })));

    let after = apply_changes(
        directory.path(),
        &before.revision,
        &[hdr_change("hud-paper-white", json!(130))],
        &backups(&directory),
    )
    .unwrap();
    assert_eq!(after.hdr.hud_paper_white, 130);
    assert_eq!(after.hdr.scene_paper_white, 190);
    let text = read_config(&directory);
    assert_eq!(
        text.match_indices("LARP_HDR_PAPER_WHITE").count(),
        1,
        "expected one canonical spelling after update"
    );
    assert!(text.contains("LARP_HDR_PAPER_WHITE = \"130\""));
    assert!(!text.contains("larp_hdr_paper_white"));

    let reset =
        reset_hdr_overrides(directory.path(), &after.revision, &backups(&directory)).unwrap();
    let text = read_config(&directory);
    assert!(!text.to_ascii_uppercase().contains("LARP_HDR_PAPER_WHITE"));
    assert!(!text.to_ascii_uppercase().contains("LARP_HDR_GAME_NITS"));
    assert_eq!(reset.hdr.hud_paper_white, 150);
    assert_eq!(reset.hdr.scene_paper_white, 203);
    assert!(!reset.hdr.overrides_active);
}

#[test]
fn black_floor_reads_graphics_game_and_returns_to_that_value_after_reset() {
    let directory = fixture(
        "[display]\nhdr = true\n\n[overrides]\nLARP_HDR_FLARE = \"0.2\"\n\n[graphics.game]\nhdr_black_floor = \"0.050\"\n",
        SUPPORTED_LMB_VERSION,
    );
    let before = load_snapshot(directory.path()).unwrap();
    let floor = setting(&before, "hdr.black-floor");
    assert_eq!(floor.value, json!(0.2));
    assert_eq!(floor.baseline, json!(0.05));
    assert!(floor.modified);
    assert!(before.hdr.black_floor_overridden);
    assert_eq!(before.hdr.black_floor, 0.2);

    let reset =
        reset_hdr_overrides(directory.path(), &before.revision, &backups(&directory)).unwrap();
    let floor = setting(&reset, "hdr.black-floor");
    assert_eq!(floor.value, json!(0.05));
    assert_eq!(floor.baseline, json!(0.05));
    assert!(!floor.modified);
    assert!(!reset.hdr.black_floor_overridden);
    assert_eq!(reset.hdr.black_floor, 0.05);
    assert!(!read_config(&directory).contains("LARP_HDR_FLARE"));
    assert!(read_config(&directory).contains("hdr_black_floor = \"0.050\""));
}

#[test]
fn hdr_values_are_validated_before_anything_is_written() {
    let directory = fixture("[display]\nhdr = true\n", SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();
    let original = fs::read(directory.path().join("lmb.toml")).unwrap();
    for (field, value) in [
        ("hud-paper-white", json!(79)),
        ("hud-paper-white", json!(501)),
        ("hud-paper-white", json!(120.5)),
        ("scene-paper-white", json!("203")),
        ("black-floor", json!(-0.005)),
        ("black-floor", json!(1.005)),
        ("black-floor", json!(0.002)),
    ] {
        let error = apply_changes(
            directory.path(),
            &before.revision,
            &[hdr_change(field, value)],
            &backups(&directory),
        )
        .unwrap_err();
        assert!(
            matches!(error, SobiaError::InvalidValue { .. }),
            "{field}: {error}"
        );
    }
    assert_eq!(
        fs::read(directory.path().join("lmb.toml")).unwrap(),
        original
    );
    assert!(!backups(&directory).exists());

    for (field, value) in [
        ("hud-paper-white", json!(80)),
        ("scene-paper-white", json!(500)),
        ("black-floor", json!(0.005)),
    ] {
        let current = load_snapshot(directory.path()).unwrap();
        let after = apply_changes(
            directory.path(),
            &current.revision,
            &[hdr_change(field, value)],
            &backups(&directory),
        )
        .unwrap();
        assert!(setting(&after, &format!("hdr.{field}")).modified);
    }
}

#[test]
fn raw_block_values_are_typed_options_and_removal_restores_inherited_default() {
    let directory = fixture("[display]\nhdr = true\n", SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();
    let view = setting(&before, "raw_block.texture_quality");
    assert_eq!(view.kind, SettingKind::Select);
    assert_eq!(view.value, Value::Null);
    assert_eq!(view.baseline, Value::Null);
    assert!(view.options.iter().any(|option| option.value == "ultra"));
    assert!(!view.modified);

    let invalid = apply_changes(
        directory.path(),
        &before.revision,
        &[change(&["raw_block", "texture_quality"], json!("melted"))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(invalid, SobiaError::InvalidValue { .. }));

    let after = apply_changes(
        directory.path(),
        &before.revision,
        &[change(&["raw_block", "texture_quality"], json!("ultra"))],
        &backups(&directory),
    )
    .unwrap();
    let text = read_config(&directory);
    assert!(text.contains("texture_quality = \"ultra\""));
    let view = setting(&after, "raw_block.texture_quality");
    assert_eq!(view.value, json!("ultra"));
    assert_eq!(view.baseline, Value::Null);
    assert!(view.modified);

    let restored = apply_changes(
        directory.path(),
        &after.revision,
        &[remove(&["raw_block", "texture_quality"])],
        &backups(&directory),
    )
    .unwrap();
    assert!(!read_config(&directory).contains("texture_quality"));
    let view = setting(&restored, "raw_block.texture_quality");
    assert_eq!(view.value, Value::Null);
    assert!(!view.modified);
}

#[test]
fn lock_is_shared_with_lmb_and_blocks_snapshot_and_writes() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();
    let lock_path = directory.path().join(".launcher-start.lock");
    let held = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .unwrap();
    held.try_lock().unwrap();

    let locked = load_snapshot(directory.path()).unwrap();
    assert!(locked.locked);
    assert_eq!(
        locked
            .notices
            .iter()
            .filter(|notice| notice.id == "lmb-lock")
            .count(),
        1
    );
    let blocked = apply_changes(
        directory.path(),
        &before.revision,
        &[change(&["display", "hdr"], json!(false))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(blocked, SobiaError::Locked));
    assert_eq!(read_config(&directory), BASE_CONFIG);

    drop(held);
    let available = load_snapshot(directory.path()).unwrap();
    assert!(!available.locked);
    apply_changes(
        directory.path(),
        &available.revision,
        &[change(&["display", "hdr"], json!(false))],
        &backups(&directory),
    )
    .unwrap();
}

#[test]
fn unknown_lmb_versions_are_visible_but_strictly_read_only() {
    let directory = fixture(BASE_CONFIG, "0.10.0");
    let snapshot = load_snapshot(directory.path()).unwrap();
    assert_eq!(snapshot.install.version.as_deref(), Some("0.10.0"));
    assert!(!snapshot.install.supported);
    assert!(!snapshot.editable);
    assert!(
        snapshot
            .read_only_reason
            .as_deref()
            .unwrap()
            .contains("0.9.1")
    );
    assert!(
        snapshot
            .pages
            .iter()
            .flat_map(|page| &page.sections)
            .flat_map(|section| &section.settings)
            .all(|setting| !setting.editable)
    );
    let error = apply_changes(
        directory.path(),
        &snapshot.revision,
        &[change(&["display", "hdr"], json!(false))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(error, SobiaError::ReadOnly { .. }));
    assert_eq!(read_config(&directory), BASE_CONFIG);
}

#[test]
fn preset_identity_requires_lmbs_current_settings_fingerprint() {
    let demo = include_str!("../../../fixtures/demo-lmb.toml");
    let verified = fixture(demo, SUPPORTED_LMB_VERSION);
    let snapshot = load_snapshot(verified.path()).unwrap();
    assert_eq!(snapshot.baseline.preset_id.as_deref(), Some("ps5_pro"));
    assert_eq!(snapshot.baseline.preset_name, "PS5 Pro");
    assert!(!snapshot.baseline.summary.contains("unverified"));

    // A stale stamp after a quality edit must not be presented as active.
    let edited = demo.replace("hair_tile_shadows = true", "hair_tile_shadows = false");
    assert_ne!(edited, demo);
    let stale = fixture(&edited, SUPPORTED_LMB_VERSION);
    let snapshot = load_snapshot(stale.path()).unwrap();
    assert_eq!(snapshot.baseline.preset_name, "PS5 Pro (unverified stamp)");
    assert!(
        snapshot
            .baseline
            .summary
            .contains("stamp missing or changed")
    );
    assert_eq!(snapshot.baseline.preset_id.as_deref(), Some("ps5_pro"));

    // Missing stamps are unverified too; the name alone is not trusted.
    let unstamped = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let snapshot = load_snapshot(unstamped.path()).unwrap();
    assert_eq!(snapshot.baseline.preset_name, "PS5 Pro (unverified stamp)");
    assert!(snapshot.baseline.summary.contains("reference"));
}

#[test]
fn the_real_vodka_keyboard_and_mouse_choice_is_available_and_preserved() {
    let config = "[meta]\nlauncher_preset = \"ps5_pro\"\n[controls]\npreset = \"vodka\"\n";
    let directory = fixture(config, SUPPORTED_LMB_VERSION);
    let snapshot = load_snapshot(directory.path()).unwrap();
    let preset = setting(&snapshot, "controls.preset");
    assert_eq!(preset.value, json!("vodka"));
    assert!(preset.editable);
    assert!(
        preset
            .options
            .iter()
            .any(|option| option.value == "vodka" && option.label == "Vodka")
    );
}

#[test]
fn builtin_profiles_apply_through_the_safe_transaction_and_preserve_personal_settings() {
    let original = format!(
        "{}\n[future]\nkeep = 'yes'\n",
        include_str!("../../../fixtures/demo-lmb.toml").replace(
            "[raw_block]\n",
            "[raw_block]\nunknown_raw_key = \"mystery\"\n"
        )
    );
    let directory = fixture(&original, SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();
    assert_eq!(before.baseline.preset_id.as_deref(), Some("ps5_pro"));
    let hud_before = setting(&before, "hdr.hud-paper-white").value.clone();

    let after = apply_builtin_profile(
        directory.path(),
        &before.revision,
        "series_x",
        &backups(&directory),
    )
    .unwrap();
    assert!(after.editable);
    assert_eq!(after.baseline.preset_id.as_deref(), Some("series_x"));
    assert_eq!(after.baseline.preset_name, "Xbox Series X");
    assert!(
        after
            .baseline
            .summary
            .contains("preset + LMB 0.9.1 defaults")
    );
    assert_eq!(
        setting(&after, "hdr.hud-paper-white").value,
        hud_before,
        "profile application must not overwrite Sobia's personal startup HDR controls"
    );
    assert_eq!(setting(&after, "display.hdr_peak_nits").value, json!(1532));
    let text = read_config(&directory);
    assert!(text.starts_with("# Synthetic LMB 0.9.1 demo configuration"));
    assert!(text.contains("[future]\nkeep = 'yes'"));
    assert!(
        !text.contains("unknown_raw_key"),
        "a built-in LMB preset owns the whole raw table, including unknown keys"
    );
    assert!(text.contains("launcher_preset = \"series_x\""));
    assert_ne!(text, original);
    let files: Vec<PathBuf> = fs::read_dir(backups(&directory))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    assert_eq!(fs::read_to_string(&files[0]).unwrap(), original);
}

#[test]
fn builtin_profiles_stamp_a_minimal_file_and_reject_unknown_names() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();
    assert!(before.baseline.preset_name.contains("unverified stamp"));
    let after = apply_builtin_profile(
        directory.path(),
        &before.revision,
        "ps5_pro",
        &backups(&directory),
    )
    .unwrap();
    assert!(after.editable);
    assert_eq!(after.baseline.preset_id.as_deref(), Some("ps5_pro"));
    assert_eq!(after.baseline.preset_name, "PS5 Pro");
    let text = read_config(&directory);
    assert!(text.contains("launcher_preset_settings = "));
    assert!(text.contains("LARP_HDR_PAPER_WHITE = \"120\""));
    let revision = after.revision;
    let error = apply_builtin_profile(
        directory.path(),
        &revision,
        "not_a_profile",
        &backups(&directory),
    )
    .unwrap_err();
    assert_eq!(error.code(), "profileNotFound");
    assert_eq!(read_config(&directory), text);
}

#[test]
fn modified_profiles_export_and_import_as_portable_toml() {
    let demo = include_str!("../../../fixtures/demo-lmb.toml").replace(
        "[raw_block]\n",
        "[raw_block]\nunknown_raw_key = \"mystery\"\n",
    );
    let directory = fixture(&demo, SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();
    let exported = export_profile(directory.path()).unwrap();
    assert_eq!(exported.suggested_file_name, "ps5-pro-modified.toml");
    assert!(exported.contents.contains("name = \"ps5_pro modified\""));
    assert!(exported.contents.contains("[graphics]"));
    assert!(!exported.contents.contains("LARP_HDR_PAPER_WHITE"));

    let preview = preview_imported_profile(&exported.contents).unwrap();
    assert_eq!(preview.name, "ps5_pro modified");
    assert!(preview.setting_count > 20);
    assert!(preview_imported_profile("not = [valid").is_err());
    assert!(preview_imported_profile("[meta]\nname = 'Empty'\n").is_err());

    let portable_ids = [
        "display.hdr",
        "display.hdr_peak_nits",
        "display.hdr_tonemap",
        "controls.first_person",
        "controls.preset",
        "ui.perf_overlay",
        "graphics.upscaler_mode",
    ];
    let original_values: Vec<Value> = portable_ids
        .iter()
        .map(|id| setting(&before, id).value.clone())
        .collect();
    let modified = apply_changes(
        directory.path(),
        &before.revision,
        &[
            change(&["display", "hdr"], json!(false)),
            change(&["display", "hdr_peak_nits"], json!(900)),
            change(&["display", "hdr_tonemap"], json!("aces")),
            change(&["controls", "first_person"], json!(false)),
            change(&["controls", "preset"], json!("default")),
            change(&["ui", "perf_overlay"], json!("off")),
            change(&["graphics", "upscaler_mode"], json!("balanced")),
        ],
        &backups(&directory),
    )
    .unwrap();
    assert_ne!(setting(&modified, "display.hdr").value, original_values[0]);
    assert_eq!(
        setting(&modified, "controls.preset").value,
        json!("default")
    );

    let after = apply_imported_profile(
        directory.path(),
        &modified.revision,
        &exported.contents,
        &backups(&directory),
    )
    .unwrap();
    assert!(after.editable);
    assert_eq!(after.baseline.preset_id, None);
    for (id, expected) in portable_ids.iter().zip(&original_values) {
        assert_eq!(
            &setting(&after, id).value,
            expected,
            "imported portable value {id} should round-trip"
        );
    }
    let text = read_config(&directory);
    assert!(text.contains("launcher_preset = \"ps5_pro modified\""));
    assert!(text.contains("launcher_preset_settings = "));
    assert!(
        text.contains("profile = \"ps5_pro\""),
        "import must not remove the personal meta.profile value absent from the file"
    );
    assert!(
        text.contains("unknown_raw_key = \"mystery\""),
        "sparse imports leave raw keys not present in the file untouched"
    );
    // Exporting the imported profile keeps its name instead of stacking "modified".
    let again = export_profile(directory.path()).unwrap();
    assert_eq!(again.suggested_file_name, "ps5-pro-modified.toml");
    assert!(again.contents.contains("name = \"ps5_pro modified\""));
}

#[test]
fn lenient_lmb_syntax_is_rendered_read_only_not_rewritten() {
    let directory = fixture(
        "; legacy comment\n[display]\nhdr = on\n",
        SUPPORTED_LMB_VERSION,
    );
    let snapshot = load_snapshot(directory.path()).unwrap();
    assert!(!snapshot.editable);
    assert!(snapshot.read_only_reason.is_some());
    assert_eq!(setting(&snapshot, "display.hdr").value, json!(true));
    let error = apply_changes(
        directory.path(),
        &snapshot.revision,
        &[change(&["display", "hdr"], json!(false))],
        &backups(&directory),
    )
    .unwrap_err();
    assert!(matches!(error, SobiaError::DocumentNotEditable { .. }));
    assert_eq!(
        read_config(&directory),
        "; legacy comment\n[display]\nhdr = on\n"
    );
}

#[test]
fn an_oversized_manifest_is_rejected_before_loading_it() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let manifest = directory.path().join("release-manifest.json");
    let file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&manifest)
        .unwrap();
    file.set_len((1 << 20) + 1).unwrap();
    drop(file);

    let snapshot = load_snapshot(directory.path()).unwrap();
    assert!(!snapshot.install.supported);
    assert!(!snapshot.editable);
    assert_eq!(snapshot.install.version, None);
    assert!(
        snapshot
            .install
            .read_only_reason
            .as_deref()
            .unwrap()
            .contains("larger than expected")
    );
}

#[test]
fn write_replaces_atomically_and_never_leaves_a_temp_file_behind() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    let before = load_snapshot(directory.path()).unwrap();
    let after = apply_changes(
        directory.path(),
        &before.revision,
        &[change(&["graphics", "upscaler_mode"], json!("quality"))],
        &backups(&directory),
    )
    .unwrap();
    assert_eq!(
        setting(&after, "graphics.upscaler_mode").value,
        json!("quality")
    );
    let temporary: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            name.contains(".sobia-")
                || std::path::Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("tmp"))
        })
        .collect();
    assert!(temporary.is_empty(), "leftover temp files: {temporary:?}");
}

#[test]
fn malformed_and_missing_documents_fail_with_specific_errors() {
    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    fs::write(directory.path().join("lmb.toml"), [0xffu8, 0xfe, 0x00]).unwrap();
    let error = load_snapshot(directory.path()).unwrap_err();
    assert!(matches!(error, SobiaError::ConfigNotUtf8));

    let directory = fixture(BASE_CONFIG, SUPPORTED_LMB_VERSION);
    fs::remove_file(directory.path().join("lmb.toml")).unwrap();
    let error = load_snapshot(directory.path()).unwrap_err();
    assert!(matches!(error, SobiaError::ConfigMissing { .. }));
}

#[test]
fn an_unrecognized_folder_is_not_treated_as_lmb_and_is_never_written() {
    let directory = tempfile::tempdir().unwrap();
    let info = inspect_install(directory.path());
    assert!(!info.is_lmb);
    assert!(!info.supported);
    assert!(load_snapshot(directory.path()).is_err());
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);

    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(directory.path().join("unrelated.txt"))
        .unwrap();
    file.write_all(b"do not touch").unwrap();
    drop(file);
    assert!(
        apply_changes(
            directory.path(),
            "deadbeef",
            &[change(&["display", "hdr"], json!(false))],
            &backups(&directory),
        )
        .is_err()
    );
    assert_eq!(
        fs::read_to_string(directory.path().join("unrelated.txt")).unwrap(),
        "do not touch"
    );
}
