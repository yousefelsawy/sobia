use std::collections::BTreeSet;

use larp_settings_core::presets::{BUILTIN_PRESETS, Preset};
use larp_settings_core::registry::{
    BlockKind, Kind, PresetScope, RAW_BLOCK_REGISTRY, REGISTRY, RawBlockDef, SettingDef, SettingId,
    Tab, When,
};
use larp_settings_core::toml::{LmbDoc, LmbValue};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::discover::SUPPORTED_LMB_VERSION;
use crate::model::{
    ApplyWhen, BaselineInfo, HdrSummary, SettingKind, SettingOption, SettingSection, SettingView,
    SettingsPage,
};

pub(crate) const HUD_OVERRIDE_KEY: &str = "LARP_HDR_PAPER_WHITE";
pub(crate) const SCENE_OVERRIDE_KEY: &str = "LARP_HDR_GAME_NITS";
pub(crate) const FLOOR_OVERRIDE_KEY: &str = "LARP_HDR_FLARE";

const MAX_TEXT_CHARS: usize = 1024;
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HdrField {
    Hud,
    Scene,
    Floor,
}

impl HdrField {
    pub(crate) const ALL: [Self; 3] = [Self::Hud, Self::Scene, Self::Floor];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Hud => "hdr.hud-paper-white",
            Self::Scene => "hdr.scene-paper-white",
            Self::Floor => "hdr.black-floor",
        }
    }

    pub(crate) fn override_key(self) -> &'static str {
        match self {
            Self::Hud => HUD_OVERRIDE_KEY,
            Self::Scene => SCENE_OVERRIDE_KEY,
            Self::Floor => FLOOR_OVERRIDE_KEY,
        }
    }

    pub(crate) fn from_override_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|field| field.override_key().eq_ignore_ascii_case(key.trim()))
    }

    fn label(self) -> &'static str {
        match self {
            Self::Hud => "HUD paper white",
            Self::Scene => "Scene paper white",
            Self::Floor => "Black floor",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Hud => {
                "Luminance target for LMB's HUD overlay in nits. Sobia pins this through the startup-only HUD override, so the HUD can be comfortable without changing the scene's paper white. This is a derived luminance value, not a monitor measurement."
            }
            Self::Scene => {
                "Paper-white target for the rendered scene in nits. Sobia writes LMB's scene startup override separately from HUD paper white, keeping the two values independent. Lower numbers dim the scene's midtones."
            }
            Self::Floor => {
                "LMB's near-black cleanup, from 0 to 1. Zero leaves it off and is the safe baseline for a scene whose black floor should stay unaffected. It is a cleanup amount, not a nits value."
            }
        }
    }

    pub(crate) fn min(self) -> f64 {
        match self {
            Self::Hud | Self::Scene => 80.0,
            Self::Floor => 0.0,
        }
    }

    pub(crate) fn max(self) -> f64 {
        match self {
            Self::Hud | Self::Scene => 500.0,
            Self::Floor => 1.0,
        }
    }

    fn step(self) -> f64 {
        match self {
            Self::Hud | Self::Scene => 1.0,
            Self::Floor => 0.005,
        }
    }

    fn unit(self) -> Option<&'static str> {
        match self {
            Self::Hud | Self::Scene => Some("nits"),
            Self::Floor => None,
        }
    }

    fn kind(self) -> SettingKind {
        match self {
            Self::Hud | Self::Scene => SettingKind::Integer,
            Self::Floor => SettingKind::Float,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum FieldRef {
    Registry(&'static SettingDef),
    Raw(&'static RawBlockDef),
    Hdr(HdrField),
}

impl FieldRef {
    pub(crate) fn id(self) -> String {
        match self {
            Self::Registry(def) => format!("{}.{}", def.section, def.key),
            Self::Raw(def) => format!("raw_block.{}", def.key),
            Self::Hdr(field) => field.id().into(),
        }
    }

    pub(crate) fn path(self) -> [String; 2] {
        match self {
            Self::Registry(def) => [def.section.to_owned(), def.key.to_owned()],
            Self::Raw(def) => ["raw_block".to_owned(), def.key.to_owned()],
            Self::Hdr(field) => ["overrides".to_owned(), field.override_key().to_owned()],
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Registry(def) => def.label,
            Self::Raw(def) => def.label,
            Self::Hdr(field) => field.label(),
        }
    }
}

pub(crate) fn registry_setting(section: &str, key: &str) -> Option<&'static SettingDef> {
    REGISTRY
        .iter()
        .find(|def| def.section == section && def.key == key && registry_setting_included(def))
}

fn registry_setting_included(def: &SettingDef) -> bool {
    if matches!(def.section, "meta" | "updates" | "overrides") {
        return false;
    }
    if def.section == "display" && matches!(def.key, "hdr_paper_white" | "monitor") {
        return false;
    }
    if def.section == "controls" && def.key == "bindings_rev" {
        return false;
    }
    true
}

pub(crate) fn raw_setting(key: &str) -> Option<&'static RawBlockDef> {
    RAW_BLOCK_REGISTRY.iter().find(|def| def.key == key)
}

/// Resolve an editable setting path. Unknown stored keys are deliberately absent:
/// they can be displayed read-only, but Sobia must not invent rules for them.
pub(crate) fn field_for_path(path: &[String]) -> Option<FieldRef> {
    let [section, key] = path else {
        return None;
    };
    if section == "overrides" {
        return HdrField::from_override_key(key).map(FieldRef::Hdr);
    }
    if section == "raw_block" {
        return raw_setting(key).map(FieldRef::Raw);
    }
    registry_setting(section, key).map(FieldRef::Registry)
}

pub(crate) fn active_preset(doc: &LmbDoc) -> Option<&'static Preset> {
    let id = doc
        .get("meta", "launcher_preset")
        .and_then(LmbValue::as_str)?;
    BUILTIN_PRESETS.iter().find(|preset| preset.name == id)
}

fn canonical_default(def: &SettingDef) -> &'static str {
    match (def.default, def.kind) {
        ("on", Kind::Bool) => "true",
        ("off", Kind::Bool) => "false",
        (value, _) => value,
    }
}

/// LMB's own quality-settings fingerprint (`preset_library.rs`, v0.9.1).
/// It covers the console, present quality values with canonical defaults, and
/// the raw block. The launcher writes the hex digest to
/// `meta.launcher_preset_settings` when a built-in preset is applied.
pub(crate) fn settings_fingerprint(doc: &LmbDoc) -> String {
    let console = doc
        .get("meta", "console")
        .and_then(LmbValue::scalar_text)
        .unwrap_or_else(|| "series-x".into());
    let quality = REGISTRY
        .iter()
        .filter(|def| {
            def.id != SettingId::GraphicsPreset && def.preset_scope == PresetScope::Quality
        })
        .map(|def| match doc.get(def.section, def.key) {
            Some(LmbValue::Array(items)) => items
                .iter()
                .filter_map(LmbValue::as_str)
                .collect::<Vec<_>>()
                .join(", "),
            value => value
                .and_then(LmbValue::scalar_text)
                .unwrap_or_else(|| canonical_default(def).to_owned()),
        });
    let raw = RAW_BLOCK_REGISTRY.iter().map(|def| {
        doc.get("raw_block", def.key)
            .and_then(LmbValue::scalar_text)
            .unwrap_or_else(|| "default".into())
    });
    let values = std::iter::once(console)
        .chain(quality)
        .chain(raw)
        .collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&values).expect("setting values are strings");
    Sha256::digest(bytes)
        .iter()
        .flat_map(|byte| {
            [
                HEX_DIGITS[usize::from(byte >> 4)],
                HEX_DIGITS[usize::from(byte & 0x0f)],
            ]
        })
        .map(char::from)
        .collect()
}

fn preset_stamp_is_current(doc: &LmbDoc) -> bool {
    doc.get("meta", "launcher_preset_settings")
        .and_then(LmbValue::as_str)
        == Some(settings_fingerprint(doc).as_str())
}

pub(crate) fn baseline_info(doc: &LmbDoc) -> BaselineInfo {
    match active_preset(doc) {
        Some(preset) => {
            let name = preset_display_name(&preset.name);
            if preset_stamp_is_current(doc) {
                BaselineInfo {
                    preset_id: Some(preset.name.clone()),
                    preset_name: name.clone(),
                    summary: format!("{name} preset + LMB {SUPPORTED_LMB_VERSION} defaults"),
                }
            } else {
                // A name alone is not proof that the preset is still active.
                // Keep its values as a useful comparison reference, but never
                // call it the active preset when LMB's stamp is missing or
                // no longer matches the current quality settings.
                BaselineInfo {
                    preset_id: Some(preset.name.clone()),
                    preset_name: format!("{name} (unverified stamp)"),
                    summary: format!(
                        "{name} reference + LMB {SUPPORTED_LMB_VERSION} defaults — preset stamp missing or changed"
                    ),
                }
            }
        }
        None => BaselineInfo {
            preset_id: None,
            preset_name: "LMB defaults".into(),
            summary: format!(
                "LMB {SUPPORTED_LMB_VERSION} defaults (no built-in preset identified)"
            ),
        },
    }
}

fn preset_display_name(id: &str) -> String {
    match id {
        "ps5_pro" => "PS5 Pro".into(),
        "series_x" => "Xbox Series X".into(),
        "series_s" => "Xbox Series S".into(),
        "low_spec_8gb" => "Low-Spec 8 GB".into(),
        "high_end_pc" => "High-End PC".into(),
        other => other.to_owned(),
    }
}

fn when_view(when: When) -> ApplyWhen {
    match when {
        When::Live => ApplyWhen::Live,
        When::FrameReset => ApplyWhen::FrameReset,
        When::Restart => ApplyWhen::Restart,
    }
}

fn choice_label(value: &str) -> String {
    if value.is_empty() {
        return "Default".into();
    }
    let words = value
        .split(['_', '-', ' '])
        .filter(|part| !part.is_empty())
        .map(|word| {
            let lower = word.to_ascii_lowercase();
            match lower.as_str() {
                "dlss" => "DLSS".into(),
                "fsr" => "FSR".into(),
                "xess" => "XeSS".into(),
                "ngx" => "NGX".into(),
                "sm86" => "SM86".into(),
                "hdr" => "HDR".into(),
                "vrr" => "VRR".into(),
                "fps" => "FPS".into(),
                "taa" => "TAA".into(),
                "msaa" => "MSAA".into(),
                "nr" => "NR".into(),
                "fg" => "FG".into(),
                "fov" => "FOV".into(),
                "f10" => "F10".into(),
                "hud" => "HUD".into(),
                "d3d12" => "D3D12".into(),
                "dldsr" => "DLDSR".into(),
                "ditto" => "Ditto".into(),
                "sr" => "SR".into(),
                _ => {
                    let mut chars = lower.chars();
                    chars
                        .next()
                        .map(|first| format!("{}{}", first.to_ascii_uppercase(), chars.as_str()))
                        .unwrap_or_default()
                }
            }
        })
        .collect::<Vec<_>>();
    let joined = words.join(" ");
    if value
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_digit() || first == '-')
    {
        value.to_owned()
    } else {
        joined
    }
}

fn option_label(def: &SettingDef, value: &str) -> String {
    match (def.key, value) {
        ("upscaler_mode", "perf") => "Performance".into(),
        ("upscaler_mode", "ultra-perf") => "Ultra performance".into(),
        ("upscaler", "dittosr") => "DittoSR".into(),
        ("upscaler", "dlss") => "DLSS".into(),
        ("upscaler", "fsr") => "FSR".into(),
        ("upscaler", "xess") => "XeSS".into(),
        ("sharpen_mode", "nis") => "NIS (NVIDIA Image Scaling)".into(),
        ("sharpen_mode", "cas") => "CAS (Contrast Adaptive Sharpening)".into(),
        ("texture_detail", "1 level down") => "One level down".into(),
        ("texture_detail", "2 levels down") => "Two levels down".into(),
        ("dlss_preset", "j") => "J".into(),
        ("dlss_preset", "k") => "K".into(),
        ("dlss_preset", "l") => "L".into(),
        ("dlss_preset", "m") => "M".into(),
        _ => choice_label(value),
    }
}

fn option_views(def: &SettingDef) -> Vec<SettingOption> {
    match def.kind {
        Kind::Enum(choices) => choices
            .iter()
            .map(|choice| SettingOption {
                value: choice.text.to_owned(),
                label: option_label(def, choice.text),
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn raw_option_views(def: &RawBlockDef) -> Vec<SettingOption> {
    if def.kind == BlockKind::Bool {
        return Vec::new();
    }
    def.choices
        .iter()
        .map(|choice| SettingOption {
            value: choice.text.to_owned(),
            label: choice_label(choice.text),
        })
        .collect()
}

fn numeric_step(values: &[f64]) -> Option<f64> {
    let mut sorted: Vec<f64> = values
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    sorted.sort_by(f64::total_cmp);
    sorted.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    sorted
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|delta| *delta > 1e-9)
        .min_by(f64::total_cmp)
        .map(|step| (step * 1_000_000.0).round() / 1_000_000.0)
}

#[allow(clippy::cast_precision_loss)]
fn numeric_metadata(def: &SettingDef) -> (Option<f64>, Option<f64>, Option<f64>, Option<String>) {
    match def.kind {
        Kind::IntRange {
            min,
            max,
            step,
            unit,
        } => (
            Some(min as f64),
            Some(max as f64),
            Some(step as f64),
            (!unit.is_empty()).then(|| unit.to_owned()),
        ),
        Kind::FloatStep { values } => {
            let min = values.iter().copied().fold(f64::INFINITY, f64::min);
            let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (
                min.is_finite().then_some(min),
                max.is_finite().then_some(max),
                numeric_step(values),
                None,
            )
        }
        _ => (None, None, None, None),
    }
}

#[allow(clippy::cast_possible_truncation)]
fn lmb_i64(value: &LmbValue) -> Option<i64> {
    match value {
        LmbValue::Int(value) => Some(*value),
        LmbValue::Float(value) if value.is_finite() => Some(value.round() as i64),
        LmbValue::Str(value) => value.trim().parse().ok(),
        _ => None,
    }
}

#[allow(clippy::cast_precision_loss)]
fn lmb_f64(value: &LmbValue) -> Option<f64> {
    match value {
        LmbValue::Int(value) => Some(*value as f64),
        LmbValue::Float(value) if value.is_finite() => Some(*value),
        LmbValue::Str(value) => value.trim().parse().ok(),
        _ => None,
    }
}

pub(crate) fn lmb_to_json(value: &LmbValue) -> Value {
    match value {
        LmbValue::Bool(value) => Value::Bool(*value),
        LmbValue::Int(value) => json!(value),
        LmbValue::Float(value) if value.is_finite() => json!(value),
        LmbValue::Float(_) => Value::Null,
        LmbValue::Str(value) | LmbValue::DateTime(value) => Value::String(value.clone()),
        LmbValue::Array(values) => Value::Array(values.iter().map(lmb_to_json).collect()),
        LmbValue::InlineTable(table) => Value::Object(
            table
                .iter()
                .map(|(key, value)| (key.clone(), lmb_to_json(value)))
                .collect(),
        ),
    }
}

fn default_json(def: &SettingDef) -> Value {
    match def.kind {
        Kind::Bool => {
            Value::Bool(larp_settings_core::toml::parse_tolerant_bool(def.default).unwrap_or(false))
        }
        Kind::Enum(choices) => choices
            .iter()
            .find(|choice| choice.text.eq_ignore_ascii_case(def.default))
            .map_or_else(
                || Value::String(def.default.to_owned()),
                |choice| Value::String(choice.text.to_owned()),
            ),
        Kind::IntRange { .. } => def
            .default
            .parse::<i64>()
            .map_or(Value::Null, |value| json!(value)),
        Kind::FloatStep { .. } => def
            .default
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map_or(Value::Null, |value| json!(value)),
        Kind::Text => Value::String(def.default.to_owned()),
    }
}

fn normalize_registry_value(def: &SettingDef, value: &LmbValue) -> Value {
    match def.kind {
        Kind::Bool => value.as_bool().map_or(Value::Null, Value::Bool),
        Kind::Enum(choices) => {
            let text = scalar_text(value);
            text.map_or(Value::Null, |text| {
                Value::String(
                    choices
                        .iter()
                        .find(|choice| choice.text.eq_ignore_ascii_case(&text))
                        .map_or(text, |choice| choice.text.to_owned()),
                )
            })
        }
        Kind::IntRange { .. } => lmb_i64(value).map_or(Value::Null, |value| json!(value)),
        Kind::FloatStep { .. } => lmb_f64(value).map_or(Value::Null, |value| json!(value)),
        Kind::Text => scalar_text(value).map_or(Value::Null, Value::String),
    }
}

fn scalar_text(value: &LmbValue) -> Option<String> {
    match value {
        LmbValue::Bool(value) => Some(value.to_string()),
        LmbValue::Int(value) => Some(value.to_string()),
        LmbValue::Float(value) => Some(value.to_string()),
        LmbValue::Str(value) => Some(value.clone()),
        _ => None,
    }
}

fn normalize_raw_value(def: &RawBlockDef, value: &LmbValue) -> Value {
    if def.kind == BlockKind::Bool {
        return value.as_bool().map_or(Value::Null, Value::Bool);
    }
    let Some(text) = scalar_text(value) else {
        return Value::Null;
    };
    def.choices
        .iter()
        .find(|choice| {
            choice.text.eq_ignore_ascii_case(&text)
                || choice
                    .text
                    .parse::<f64>()
                    .ok()
                    .zip(text.parse::<f64>().ok())
                    .is_some_and(|(left, right)| (left - right).abs() < 1e-9)
        })
        .map_or_else(
            || Value::String(text),
            |choice| Value::String(choice.text.to_owned()),
        )
}

fn stored_number(doc: &LmbDoc, section: &str, key: &str) -> Option<i64> {
    let value = doc.get(section, key)?;
    lmb_i64(value)
}

fn override_raw<'a>(doc: &'a LmbDoc, key: &str) -> Option<&'a LmbValue> {
    // LMB normalizes environment names to uppercase in sorted-key order, so a
    // later lowercase spelling wins. LmbDoc's table is also sorted; take the
    // last case-insensitive match to report the effective value.
    doc.section("overrides")
        .filter(|(name, _)| name.trim().eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
        .last()
}

fn coupled_paper_white(doc: &LmbDoc) -> Option<i64> {
    stored_number(doc, "display", "hdr_paper_white").filter(|value| (80..=500).contains(value))
}

fn hud_fallback(doc: &LmbDoc) -> i64 {
    // LMB's HUD paper white defaults to 150 only when the launcher has not
    // emitted its coupled display.hdr_paper_white pair. The scene defaults to
    // 203 in that case.
    coupled_paper_white(doc).unwrap_or(150)
}

fn scene_fallback(doc: &LmbDoc) -> i64 {
    coupled_paper_white(doc).unwrap_or(203)
}

fn stored_floor(doc: &LmbDoc) -> Option<f64> {
    // LMB v0.9.1 keeps this non-canonical game key in [graphics.game]. The
    // stored value is commonly a string such as "0.050".
    doc.get("graphics.game", "hdr_black_floor")
        .and_then(lmb_f64)
        .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
}

pub(crate) fn value_for_field(field: FieldRef, doc: &LmbDoc) -> Value {
    match field {
        FieldRef::Registry(def) => doc.get(def.section, def.key).map_or_else(
            || default_json(def),
            |value| normalize_registry_value(def, value),
        ),
        FieldRef::Raw(def) => doc
            .get("raw_block", def.key)
            .map_or(Value::Null, |value| normalize_raw_value(def, value)),
        FieldRef::Hdr(hdr) => {
            let raw = override_raw(doc, hdr.override_key());
            match hdr {
                HdrField::Hud => json!(raw.and_then(lmb_i64).unwrap_or_else(|| hud_fallback(doc))),
                HdrField::Scene => {
                    json!(raw.and_then(lmb_i64).unwrap_or_else(|| scene_fallback(doc)))
                }
                HdrField::Floor => raw
                    .and_then(lmb_f64)
                    .or_else(|| stored_floor(doc))
                    .unwrap_or(0.0)
                    .into(),
            }
        }
    }
}

fn hdr_override_present(doc: &LmbDoc, field: HdrField) -> bool {
    let Some(value) = override_raw(doc, field.override_key()) else {
        return false;
    };
    match field {
        HdrField::Hud | HdrField::Scene => lmb_i64(value).is_some(),
        HdrField::Floor => lmb_f64(value).is_some(),
    }
}

pub(crate) fn baseline_for_field(field: FieldRef, preset: Option<&Preset>, doc: &LmbDoc) -> Value {
    match field {
        FieldRef::Registry(def) => {
            if def.preset_scope == PresetScope::Quality
                && let Some(preset) = preset
                && let Some(value) = preset.settings.get(def.section, def.key)
            {
                return normalize_registry_value(def, value);
            }
            default_json(def)
        }
        FieldRef::Raw(def) => preset
            .and_then(|preset| preset.settings.get("raw_block", def.key))
            .map_or(Value::Null, |value| normalize_raw_value(def, value)),
        FieldRef::Hdr(hdr) => match hdr {
            HdrField::Hud => json!(hud_fallback(doc)),
            HdrField::Scene => json!(scene_fallback(doc)),
            HdrField::Floor => json!(stored_floor(doc).unwrap_or(0.0)),
        },
    }
}

pub(crate) fn values_equal(field: FieldRef, left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => {
            let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) else {
                return false;
            };
            (a - b).abs() < 1e-9
        }
        (Value::String(a), Value::String(b))
            if matches!(
                field,
                FieldRef::Registry(def) if matches!(def.kind, Kind::Enum(_))
            ) || matches!(field, FieldRef::Raw(def) if def.kind != BlockKind::Bool) =>
        {
            a.eq_ignore_ascii_case(b)
        }
        (Value::Null, Value::Null) => true,
        _ => left == right,
    }
}

fn description_for(def: &SettingDef) -> String {
    setting_description(def.key).unwrap_or_else(|| {
        format!(
            "{} is an LMB {} setting. It is saved in the shared lmb.toml file and applied the next time LMB reads its settings.",
            def.label,
            if def.tier == larp_settings_core::registry::Tier::Experimental {
                "experimental"
            } else {
                "display"
            }
        )
    })
}

fn setting_description(key: &str) -> Option<String> {
    let text = match key {
        "upscaler" => {
            "Which upscaler renders the image: DLSS, FSR, XeSS, or another installed option. Availability depends on your GPU and the related DLLs."
        }
        "upscaler_mode" => {
            "How much render resolution goes into the upscaler. Quality and balanced modes trade a little softness for fewer rendered pixels."
        }
        "dlss_preset" => {
            "DLSS model preset. Newer letters use newer transformer presets; they can look cleaner and cost slightly more performance."
        }
        "ray_reconstruction" => {
            "Enables DLSS Ray Reconstruction for cleaner ray-traced detail. Requires a supported NVIDIA setup."
        }
        "rr_mode" => {
            "Ray Reconstruction's own quality scale. It is independent of the main upscaling quality."
        }
        "fg_camera" => {
            "Camera mode for generated frames: the game's real projection or a smoothed projected camera."
        }
        "fg_backend" => {
            "Which frame-generation backend produces extra frames. Auto lets LMB choose based on the GPU."
        }
        "fg_multiplier" => {
            "How many frames are generated between real frames. Off disables frame generation."
        }
        "latency_mode" => {
            "NVIDIA Reflex or frame-warp latency control. Boost keeps clocks higher while the game runs."
        }
        "sharpening" => {
            "Restores edge definition after upscaling. High values quickly look artificial; 0.3 is the moderate current value."
        }
        "sharpen_mode" => {
            "The sharpening filter: NVIDIA Image Scaling or Contrast Adaptive Sharpening."
        }
        "texture_detail" => {
            "Keeps textures at their authored detail or intentionally lowers them by one or two levels."
        }
        "texture_bias" => {
            "Texture level-of-detail bias. Negative values prefer sharper, higher-resolution textures."
        }
        "rt_ultra" => {
            "Ray tracing quality preset. Crisp reduces some ray work in exchange for a sharper image."
        }
        "motion_blur" => "Turns the game's camera and object motion blur on or off.",
        "depth_of_field" => "Turns the game's depth-of-field blur on or off.",
        "vignette" => {
            "The darkened corners around the picture. Off gives a cleaner, flatter frame edge."
        }
        "aim_vignette" => "The vignette the game adds while aiming.",
        "heatwave" => "Heat-haze distortion over hot surfaces.",
        "view_distance" => {
            "Multiplier for object draw distance. Higher values keep geometry farther out at a CPU and GPU cost."
        }
        "soft_shadows" => {
            "Shadow filtering quality. Higher settings soften edges at an extra GPU cost."
        }
        "lod_scale" => {
            "Multiplier for object detail distance. Higher values keep detailed models farther from the camera."
        }
        "aniso_16" => {
            "16x anisotropic filtering keeps angled textures sharp without changing their authored resolution."
        }
        "hair_tile_shadows" => {
            "Per-strand hair shadowing. Turning it off can recover a little GPU time."
        }
        "tree_tessellation" => {
            "Adds geometric detail to trees. It improves silhouettes and costs GPU time."
        }
        "directional_shadow_quality" => "Quality of the sun's directional shadows.",
        "sun_shadow_sharpness" => {
            "How crisp sun-shadow edges appear. The game's own value is 100; higher values narrow the penumbra."
        }
        "local_shadow_quality" => {
            "Quality of shadows cast by local lights such as lamps and signs."
        }
        "volumetrics_quality" => "Quality and cost of fog, haze, and visible light shafts.",
        "reflection_quality" => "Quality of screen-space reflections.",
        "water_quality" => "Water shading, reflection, and surface detail quality.",
        "card_budget" => {
            "LMB's video-memory budget control. Zero lets LMB use its automatic policy."
        }
        "scaling_mode" => {
            "The title's internal render scale before upscaling. Lower renders fewer pixels and looks softer."
        }
        "taa" => {
            "The game's temporal anti-aliasing value. Zero turns it off; higher values increase its contribution."
        }
        "stream_budget" => {
            "Texture streaming budget in LMB's units. Zero uses LMB's default policy."
        }
        "motion_blur_scale" => "Strength multiplier for motion-blur trails.",
        "motion_blur_limit" => "Maximum motion-blur length. Higher values allow longer trails.",
        "gamma" => {
            "SDR gamma stored in the game's 0 to 30 steps. The default of 15 represents gamma 2.4."
        }
        "resolution" => {
            "The output size LMB asks the title to render. Match monitor follows the active display."
        }
        "window_mode" => "Borderless, fullscreen, or a regular window.",
        "frame_pacing" => {
            "How LMB paces presentation. Auto VRR works with variable-refresh displays; Manual follows the frame-rate cap and VSync settings."
        }
        "frame_rate" => "The title's frame-rate cap in frames per second. Zero leaves it uncapped.",
        "vsync" => "Synchronizes presentation to the display's refresh cycle.",
        "no_tearing" => {
            "Uses the driver's tearing-allowed presentation path where the display and runtime support it."
        }
        "sync_interval" => {
            "How many refreshes a frame may wait. Zero lets the runtime choose; one is traditional VSync."
        }
        "background_fps" => {
            "Frame-rate cap while the game window is unfocused. Zero leaves background rendering uncapped."
        }
        "hdr" => {
            "Turns HDR output on or off. HDR luminance controls below are only useful when this is on."
        }
        "hdr_auto" => "Lets LMB detect HDR support on the active display automatically.",
        "hdr_tonemap" => {
            "Selects the HDR tone-mapping curve. Each curve changes highlight roll-off, contrast, and colour in a different way."
        }
        "hdr_peak_nits" => {
            "The brightest highlight target in nits. Match it to your display's HDR peak instead of choosing the highest number by habit."
        }
        "hdr_brightness" => {
            "An overall HDR brightness multiplier. Keep it neutral unless the picture still needs adjustment after peak and paper white are set."
        }
        "kbm_enabled" => "Enables keyboard and mouse input alongside controllers.",
        "keyboard_driving" => {
            "Lets the keyboard steer while a controller or mixed input is also active."
        }
        "mixed_input" => "Allows keyboard, mouse, and controller input in the same session.",
        "prompts" => {
            "Which button glyphs the game shows. Auto follows the input in use; Keys uses PC keycaps."
        }
        "preset" => {
            "The keyboard and mouse bind layout. A stored preset not listed here is left untouched until you choose a new one."
        }
        "first_person" => "Enables the game's optional first-person view on foot and in vehicles.",
        "pad_first_person" => "The controller shortcut used to toggle first person.",
        "ds_haptics" => {
            "Enables DualSense haptic feedback when a supported controller is connected."
        }
        "ds_ps5_feel" => {
            "Uses the controller's PS5-style feedback profile automatically or explicitly."
        }
        "ds_haptics_gain" => {
            "Adjusts haptic strength in decibels. Negative values are quieter, positive values stronger."
        }
        "ds_triggers" => "Enables adaptive-resistance effects on DualSense triggers.",
        "ds_trigger_strength" => {
            "How strongly adaptive trigger resistance is applied, as a percentage."
        }
        "ds_trigger_rumble" => {
            "Lets trigger effects include vibration where the controller supports it."
        }
        "ds_speaker" => {
            "Enables the DualSense controller's built-in speaker where the game sends audio to it."
        }
        "ds_speaker_gain" => "Adjusts controller speaker volume in decibels.",
        "ds_police_radio" => {
            "Routes the game's radio or dispatch effects through the DualSense speaker."
        }
        "ds_lightbar" => "Enables the DualSense lightbar colours and effects.",
        "ds_touchpad_map" => "Lets the DualSense touchpad open the map.",
        "perf_overlay" => "The in-game LMB performance HUD: off, compact, or a fuller readout.",
        "perf_overlay_style" => "The visual style of LMB's in-game FPS monitor.",
        "overlay_style" => {
            "The style of the F10 settings panel. This does not change Sobia's own interface."
        }
        "panel_corner" => "The corner in which the F10 panel opens in game.",
        "hud_specs" => "Shows hardware specifications inside LMB's HUD when supported.",
        "shader_toast" => "Shows a notification when LMB compiles or prepares a shader.",
        "reduce_motion" => {
            "Reduces animation in LMB's in-game interface. Sobia also honours its own motion preference."
        }
        "boot_hint" => "Shows the startup shortcut reminder for the in-game panel.",
        "pad_chord" => "Enables the controller chord that opens LMB's overlay.",
        "legacy_audio_clamp" => "Keeps the older, more conservative audio-level clamp behaviour.",
        "movies" => "Whether LMB plays the title's startup movies. Off gets to gameplay sooner.",
        "low_memory" => {
            "LMB's memory-saving policy. Auto adapts to the machine; On favours lower memory use over cache retention."
        }
        "prewarm_tier" => {
            "How aggressively LMB prepares shaders before play: full, smart, essential, fast, or off."
        }
        "compile_speed" => {
            "How many CPU threads LMB uses to compile shaders. Auto chooses a balance; lower settings leave more CPU headroom."
        }
        "vram_limit" => {
            "A percentage cap for the title's video-memory budget. Off uses the automatic budget."
        }
        "shader_replace" => {
            "Controls LMB's shader replacement behaviour. Leave it on Auto unless you are troubleshooting with a specific guide."
        }
        "sm86_fg" => {
            "Enables the SM86 frame-generation experiment. Keep it off unless that path is useful on your GPU."
        }
        "sm86_fg_engine" => "Selects which backend the SM86 experiment runs on.",
        "sm86_fg_hud" => "Shows the SM86 experiment's diagnostic HUD.",
        "ui_half" => {
            "Lets LMB reduce HUD and UI resolution for extra performance. Default keeps LMB's own choice."
        }
        "dlss_nr" => "Enables DLSS 5 Neural Rendering on hardware and builds that support it.",
        "dlss_nr_intensity" => "Overall intensity of Neural Rendering effects, from 0 to 100%.",
        "dlss_nr_structure" => "Strength of Neural Rendering's structure detail component.",
        "dlss_nr_tone" => "Tone balance applied by Neural Rendering, as a percentage.",
        "dlss_nr_skin" => "Strength of Neural Rendering's skin-detail treatment.",
        "dlss_nr_build" => "Which DLSS 5 Neural Rendering model build to use.",
        "rt_gi_ultra" => "Enables the more expensive ray-traced global illumination mode.",
        "path_tracing" => {
            "Enables the title's path-traced lighting at the off, lite, or full level. It is expensive and hardware-dependent."
        }
        "frame_warp_with_fg" => "Allows frame warp to stay active when frame generation is on.",
        "mfg_unlocker" => {
            "Lets LMB's multi-frame-generation unlocker choose automatically or stay off."
        }
        "first_person_fov" => {
            "First-person field of view in degrees. Zero keeps the title's camera."
        }
        "weather_fix" => "Keeps LMB's weather compatibility correction enabled.",
        "rain_fix" => "Keeps LMB's rain-rendering compatibility correction enabled.",
        "water_disturber_order" => {
            "Keeps LMB's water-disturbance processing order correction enabled."
        }
        "achievements" => {
            "Enables LMB's built-in achievement tracking. It does not download or unlock achievements elsewhere."
        }
        "monitor" => "Monitor selection.",
        _ => return None,
    };
    Some(text.into())
}

fn source_label(field: FieldRef) -> String {
    match field {
        FieldRef::Registry(_) => "LMB registry setting".into(),
        FieldRef::Raw(_) => "LMB raw engine block".into(),
        FieldRef::Hdr(_) => "HDR startup override".into(),
    }
}

fn make_view(
    field: FieldRef,
    doc: &LmbDoc,
    preset: Option<&Preset>,
    globally_editable: bool,
) -> SettingView {
    let (kind, options, min, max, step, unit, when, preset_owned) = match field {
        FieldRef::Registry(def) => {
            let (min, max, step, unit) = numeric_metadata(def);
            let kind = match def.kind {
                Kind::Bool => SettingKind::Boolean,
                Kind::Enum(_) => SettingKind::Select,
                Kind::IntRange { .. } => SettingKind::Integer,
                Kind::FloatStep { .. } => SettingKind::Float,
                Kind::Text => SettingKind::Text,
            };
            (
                kind,
                option_views(def),
                min,
                max,
                step,
                unit,
                Some(when_view(def.when)),
                def.preset_scope == PresetScope::Quality,
            )
        }
        FieldRef::Raw(def) => (
            if def.kind == BlockKind::Bool {
                SettingKind::Boolean
            } else {
                SettingKind::Select
            },
            raw_option_views(def),
            None,
            None,
            None,
            None,
            Some(when_view(def.when)),
            preset.is_some(),
        ),
        FieldRef::Hdr(hdr) => (
            hdr.kind(),
            Vec::new(),
            Some(hdr.min()),
            Some(hdr.max()),
            Some(hdr.step()),
            hdr.unit().map(str::to_owned),
            Some(ApplyWhen::NextLaunch),
            false,
        ),
    };

    let value = value_for_field(field, doc);
    let baseline = baseline_for_field(field, preset, doc);
    let modified = !values_equal(field, &value, &baseline);
    let description = match field {
        FieldRef::Registry(def) => description_for(def),
        FieldRef::Raw(def) => format!(
            "Low-level LMB engine value for '{}'. Prefer the friendly controls on other pages; change this only when you know the result you want.",
            def.label
        ),
        FieldRef::Hdr(field) => field.description().into(),
    };

    SettingView {
        id: field.id(),
        path: field.path().to_vec(),
        label: field.label().into(),
        description,
        kind,
        value,
        baseline,
        modified,
        editable: globally_editable,
        unit,
        min,
        max,
        step,
        options,
        when,
        source: source_label(field),
        preset_owned,
    }
}

pub(crate) fn normalize_input(field: FieldRef, value: &Value) -> Result<Value, String> {
    match field {
        FieldRef::Registry(def) => normalize_registry_input(def, value),
        FieldRef::Raw(def) => normalize_raw_input(def, value),
        FieldRef::Hdr(field) => normalize_hdr_input(field, value),
    }
}

fn normalize_registry_input(def: &SettingDef, value: &Value) -> Result<Value, String> {
    match def.kind {
        Kind::Bool => value
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| "expected a boolean (true or false)".into()),
        Kind::Enum(choices) => {
            let text = value
                .as_str()
                .ok_or_else(|| "expected one of the listed choices".to_owned())?;
            choices
                .iter()
                .find(|choice| choice.text.eq_ignore_ascii_case(text))
                .map(|choice| Value::String(choice.text.to_owned()))
                .ok_or_else(|| format!("'{text}' is not an allowed choice"))
        }
        Kind::IntRange {
            min,
            max,
            step,
            unit,
        } => {
            let number = value
                .as_i64()
                .ok_or_else(|| "expected a whole number".to_owned())?;
            if def.id == SettingId::FirstPersonFov && number == 0 {
                return Ok(json!(0));
            }
            if number < min || number > max {
                return Err(format!("expected a value from {min} to {max}"));
            }
            if (number - min) % step != 0 {
                return Err(format!("expected a multiple of {step} from {min} ({unit})"));
            }
            Ok(json!(number))
        }
        Kind::FloatStep { values } => {
            let number = value
                .as_f64()
                .filter(|number| number.is_finite())
                .ok_or_else(|| "expected a finite number".to_owned())?;
            if !values.iter().any(|allowed| (number - allowed).abs() < 1e-6) {
                return Err("this value is not in LMB's allowed list".into());
            }
            Ok(json!(number))
        }
        Kind::Text => {
            let text = value.as_str().ok_or_else(|| "expected text".to_owned())?;
            if text.chars().count() > MAX_TEXT_CHARS {
                return Err(format!("text is longer than {MAX_TEXT_CHARS} characters"));
            }
            if text.chars().any(char::is_control) {
                return Err("control characters are not allowed".into());
            }
            Ok(Value::String(text.to_owned()))
        }
    }
}

fn normalize_raw_input(def: &RawBlockDef, value: &Value) -> Result<Value, String> {
    if def.kind == BlockKind::Bool {
        return value
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| "expected a boolean (true or false)".into());
    }
    let text = value
        .as_str()
        .ok_or_else(|| "expected one of the listed choices".to_owned())?;
    def.choices
        .iter()
        .find(|choice| {
            choice.text.eq_ignore_ascii_case(text)
                || choice
                    .text
                    .parse::<f64>()
                    .ok()
                    .zip(text.parse::<f64>().ok())
                    .is_some_and(|(left, right)| (left - right).abs() < 1e-9)
        })
        .map(|choice| Value::String(choice.text.to_owned()))
        .ok_or_else(|| format!("'{text}' is not one of LMB's raw-block choices"))
}

fn normalize_hdr_input(field: HdrField, value: &Value) -> Result<Value, String> {
    match field {
        HdrField::Hud | HdrField::Scene => {
            let number = value
                .as_i64()
                .ok_or_else(|| "expected a whole number of nits".to_owned())?;
            if !(80..=500).contains(&number) {
                return Err("expected a value from 80 to 500 nits".into());
            }
            Ok(json!(number))
        }
        HdrField::Floor => {
            let number = value
                .as_f64()
                .filter(|number| number.is_finite())
                .ok_or_else(|| "expected a finite number".to_owned())?;
            if !(0.0..=1.0).contains(&number) {
                return Err("expected a value from 0 to 1".into());
            }
            if ((number / 0.005).round() * 0.005 - number).abs() > 1e-6 {
                return Err("expected a value in 0.005 steps".into());
            }
            Ok(json!(
                ((number / 0.005).round() * 0.005 * 1_000.0).round() / 1_000.0
            ))
        }
    }
}

/// Convert a normalized UI value into what LMB stores in lmb.toml.
pub(crate) fn storage_value(field: FieldRef, normalized: &Value) -> Result<Value, String> {
    match field {
        FieldRef::Hdr(HdrField::Floor) => normalized
            .as_f64()
            .map(|value| Value::String(format!("{value:.3}")))
            .ok_or_else(|| "invalid black-floor value".into()),
        FieldRef::Hdr(_) => normalized
            .as_i64()
            .map(|value| Value::String(value.to_string()))
            .ok_or_else(|| "invalid HDR luminance value".into()),
        FieldRef::Raw(def) if def.kind != BlockKind::Bool => normalized
            .as_str()
            .map(|value| Value::String(value.to_owned()))
            .ok_or_else(|| "raw-block values must be stored as text".into()),
        _ => Ok(normalized.clone()),
    }
}

struct PageBuilder {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    icon: &'static str,
    sections: Vec<SectionBuilder>,
}

struct SectionBuilder {
    id: String,
    title: String,
    description: Option<String>,
    settings: Vec<SettingView>,
}

impl PageBuilder {
    fn new(id: &'static str) -> Self {
        let (title, subtitle, icon) = match id {
            "graphics" => (
                "Graphics",
                "Upscaling, frame generation, lighting and detail — explained in plain language.",
                "sliders-horizontal",
            ),
            "display" => (
                "Display & HDR",
                "Screen pacing plus explicit HDR controls. HUD brightness and scene paper white stay separate.",
                "monitor",
            ),
            "controls" => (
                "Controls",
                "Input, first-person behaviour, and controller feedback.",
                "gamepad-2",
            ),
            "hud" => (
                "HUD & overlay",
                "What LMB itself draws in game: its performance HUD, F10 panel, and on-screen notices.",
                "panels-top-left",
            ),
            "launch" => (
                "Launch",
                "Memory, shader preparation, and startup options. Sobia still launches through LMB's official headless path.",
                "rocket",
            ),
            _ => (
                "Advanced",
                "Experimental and low-level engine values. Change one at a time and keep track of your working setup.",
                "terminal",
            ),
        };
        Self {
            id,
            title,
            subtitle,
            icon,
            sections: Vec::new(),
        }
    }

    fn push(&mut self, section_id: &str, section_title: &str, view: SettingView) {
        if let Some(section) = self
            .sections
            .iter_mut()
            .find(|section| section.id == section_id)
        {
            section.settings.push(view);
            return;
        }
        self.sections.push(SectionBuilder {
            id: section_id.into(),
            title: section_title.into(),
            description: None,
            settings: vec![view],
        });
    }
}

fn page_and_group(def: &SettingDef) -> (&'static str, &'static str, &'static str) {
    let key = def.key;
    match def.tab {
        Tab::Graphics => {
            if def.section == "display" {
                return ("display", "picture", "Picture");
            }
            let group = match key {
                "upscaler" | "upscaler_mode" | "dlss_preset" | "sharpen_mode" | "sharpening"
                | "scaling_mode" | "taa" | "texture_detail" | "texture_bias" => {
                    ("upscaling", "Upscaling & sharpening")
                }
                "fg_camera" | "fg_backend" | "fg_multiplier" | "latency_mode" => {
                    ("frame-generation", "Frame generation & latency")
                }
                "ray_reconstruction" | "rr_mode" | "rt_ultra" => ("ray-tracing", "Ray tracing"),
                "soft_shadows"
                | "directional_shadow_quality"
                | "sun_shadow_sharpness"
                | "local_shadow_quality"
                | "volumetrics_quality"
                | "reflection_quality"
                | "water_quality"
                | "aniso_16"
                | "hair_tile_shadows"
                | "tree_tessellation"
                | "view_distance"
                | "lod_scale" => ("lighting-detail", "Lighting & detail"),
                "motion_blur" | "motion_blur_scale" | "motion_blur_limit" | "depth_of_field"
                | "vignette" | "aim_vignette" | "heatwave" => ("effects", "Effects & camera"),
                "card_budget" | "stream_budget" => ("streaming", "Textures, streaming & memory"),
                _ => ("other", "More graphics"),
            };
            ("graphics", group.0, group.1)
        }
        Tab::DisplayHdr => {
            let group = match key {
                "hdr" | "hdr_tonemap" | "hdr_peak_nits" => ("hdr-output", "HDR output"),
                "hdr_auto" | "hdr_brightness" => ("hdr-behaviour", "HDR behaviour"),
                _ => ("screen", "Screen & pacing"),
            };
            ("display", group.0, group.1)
        }
        Tab::Controls => {
            let group = match key {
                "kbm_enabled" | "keyboard_driving" | "mixed_input" | "prompts" | "preset" => {
                    ("input", "Input & prompts")
                }
                "first_person" | "pad_first_person" => ("first-person", "First person"),
                key if key.starts_with("ds_") => ("dualsense", "DualSense"),
                _ => ("other", "More controls"),
            };
            ("controls", group.0, group.1)
        }
        Tab::OverlayHud => {
            let group = if key == "reduce_motion" || key == "ui_half" {
                ("game-ui", "In-game interface")
            } else if def.section == "achievements" {
                ("tracking", "Tracking")
            } else {
                ("overlay", "Performance HUD & overlays")
            };
            ("hud", group.0, group.1)
        }
        Tab::Experimental => ("advanced", "experimental", "Experimental"),
        Tab::PreLaunch => {
            if key == "ui_half" {
                ("hud", "game-ui", "In-game interface")
            } else {
                ("launch", "startup", "Startup & memory")
            }
        }
    }
}

const PAGE_ORDER: &[&str] = &[
    "graphics", "display", "controls", "hud", "launch", "advanced",
];

fn group_order(page: &str, group: &str) -> usize {
    let order: &[&str] = match page {
        "graphics" => &[
            "upscaling",
            "frame-generation",
            "ray-tracing",
            "lighting-detail",
            "effects",
            "streaming",
            "other",
        ],
        "display" => &[
            "hdr-startup",
            "hdr-output",
            "hdr-behaviour",
            "screen",
            "picture",
        ],
        "controls" => &["input", "first-person", "dualsense", "other"],
        "hud" => &["overlay", "game-ui", "tracking"],
        "launch" => &["startup"],
        _ => &["experimental", "raw-block", "unmapped"],
    };
    order
        .iter()
        .position(|candidate| *candidate == group)
        .unwrap_or(99)
}

pub(crate) fn build_pages(
    doc: &LmbDoc,
    globally_editable: bool,
) -> (Vec<SettingsPage>, HdrSummary, usize, BaselineInfo) {
    let preset = active_preset(doc);
    let baseline = baseline_info(doc);
    let mut pages: Vec<PageBuilder> = PAGE_ORDER.iter().map(|id| PageBuilder::new(id)).collect();
    let mut consumed: BTreeSet<(String, String)> = BTreeSet::new();

    for def in REGISTRY.iter().filter(|def| registry_setting_included(def)) {
        let (page_id, section_id, section_title) = page_and_group(def);
        let Some(page) = pages.iter_mut().find(|page| page.id == page_id) else {
            continue;
        };
        consumed.insert((def.section.into(), def.key.into()));
        page.push(
            section_id,
            section_title,
            make_view(FieldRef::Registry(def), doc, preset, globally_editable),
        );
    }

    if let Some(page) = pages.iter_mut().find(|page| page.id == "display") {
        for field in HdrField::ALL {
            page.push(
                "hdr-startup",
                "HDR luminance & black floor",
                make_view(FieldRef::Hdr(field), doc, preset, globally_editable),
            );
        }
    }

    if let Some(page) = pages.iter_mut().find(|page| page.id == "advanced") {
        for def in RAW_BLOCK_REGISTRY {
            consumed.insert(("raw_block".into(), def.key.into()));
            page.push(
                "raw-block",
                "Engine raw block",
                make_view(FieldRef::Raw(def), doc, preset, globally_editable),
            );
        }
    }

    // Preserve and expose unmapped scalar entries read-only, using a stable
    // synthetic id. They are never eligible for apply_changes.
    let mut read_only_count = 0usize;
    let mut preserved_bindings = 0usize;
    let sections = [
        "audio",
        "controls",
        "display",
        "graphics",
        "overrides",
        "raw_block",
        "ui",
    ];
    for section in sections {
        for (key, value) in doc.section(section) {
            if consumed.contains(&(section.to_owned(), key.to_owned())) {
                continue;
            }
            if section == "overrides" && HdrField::from_override_key(key).is_some() {
                continue;
            }
            if section == "display" && key == "hdr_paper_white" {
                continue;
            }
            if matches!(section, "controls" if key == "bindings_rev") {
                continue;
            }
            read_only_count += 1;
            if let Some(page) = pages.iter_mut().find(|page| page.id == "advanced") {
                page.push(
                    "unmapped",
                    "Stored values outside this editor",
                    SettingView {
                        id: format!("saved.{section}.{key}"),
                        path: vec![section.into(), key.into()],
                        label: choice_label(key),
                        description: "This value is saved in lmb.toml but is not part of Sobia's mapped LMB 0.9.1 editor. It is shown read-only and Sobia will preserve it when you edit other settings.".into(),
                        kind: SettingKind::ReadOnly,
                        value: lmb_to_json(value),
                        baseline: Value::Null,
                        modified: false,
                        editable: false,
                        unit: None,
                        min: None,
                        max: None,
                        step: None,
                        options: Vec::new(),
                        when: None,
                        source: "Preserved value".into(),
                        preset_owned: false,
                    },
                );
            }
        }
    }
    // Nested input bindings are intentionally not edited by the 0.1 boundary.
    if doc.get("controls", "bindings").is_some() {
        preserved_bindings = 1;
    }
    let _ = (read_only_count, preserved_bindings);

    let hdr = build_hdr_summary(doc, &pages);
    let mut output = Vec::new();
    for mut page in pages {
        page.sections
            .sort_by_key(|section| group_order(page.id, &section.id));
        for section in &mut page.sections {
            // HDR output is intentionally placed before HDR behavior and screen.
            if page.id == "display" && section.id == "hdr-output" {
                section.description = Some(
                "HDR output switches and tone mapping. Sobia's HDR studio above shows peak brightness plus the separate startup targets.".into(),
                );
            }
            if page.id == "display" && section.id == "hdr-startup" {
                section.description = Some(
                    "Written to [overrides] as startup values. This keeps the HUD and the scene on separate luminance targets, unlike LMB's coupled Paper White control.".into(),
                );
            }
            if page.id == "advanced" && section.id == "unmapped" {
                section.description = if preserved_bindings > 0 {
                    Some("Includes values Sobia doesn't map yet, plus the nested input bindings it preserves untouched. Only mapped settings above are editable.".into())
                } else {
                    Some("Values Sobia doesn't map yet are preserved and shown read-only.".into())
                };
            }
        }
        page.sections.retain(|section| !section.settings.is_empty());
        output.push(SettingsPage {
            id: page.id.into(),
            title: page.title.into(),
            subtitle: page.subtitle.into(),
            icon: page.icon.into(),
            sections: page
                .sections
                .into_iter()
                .map(|section| SettingSection {
                    id: section.id,
                    title: section.title,
                    description: section.description,
                    settings: section.settings,
                })
                .collect(),
        });
    }

    let changed_count = output
        .iter()
        .flat_map(|page| &page.sections)
        .flat_map(|section| &section.settings)
        .filter(|setting| setting.modified)
        .count();

    (output, hdr, changed_count, baseline)
}

fn hdr_value(pages: &[PageBuilder], id: &str) -> Value {
    pages
        .iter()
        .flat_map(|page| &page.sections)
        .flat_map(|section| &section.settings)
        .find(|setting| setting.id == id)
        .map_or(Value::Null, |setting| setting.value.clone())
}

fn build_hdr_summary(doc: &LmbDoc, pages: &[PageBuilder]) -> HdrSummary {
    let enabled = matches!(
        value_for_field(
            FieldRef::Registry(registry_setting("display", "hdr").expect("registry HDR setting")),
            doc
        ),
        Value::Bool(true)
    );
    let tonemap = value_for_field(
        FieldRef::Registry(
            registry_setting("display", "hdr_tonemap").expect("registry tone-map setting"),
        ),
        doc,
    )
    .as_str()
    .unwrap_or("vanilla")
    .to_owned();
    let tonemap_label = registry_setting("display", "hdr_tonemap")
        .map_or_else(|| choice_label(&tonemap), |def| option_label(def, &tonemap));
    let peak_nits = value_for_field(
        FieldRef::Registry(
            registry_setting("display", "hdr_peak_nits").expect("registry peak setting"),
        ),
        doc,
    )
    .as_u64()
    .and_then(|value| u32::try_from(value).ok())
    .unwrap_or(0);
    let hud_paper_white = hdr_value(pages, HdrField::Hud.id())
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(150);
    let scene_paper_white = hdr_value(pages, HdrField::Scene.id())
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(203);
    let black_floor = hdr_value(pages, HdrField::Floor.id())
        .as_f64()
        .unwrap_or(0.0);
    let hud_overridden = hdr_override_present(doc, HdrField::Hud);
    let scene_overridden = hdr_override_present(doc, HdrField::Scene);
    let black_floor_overridden = hdr_override_present(doc, HdrField::Floor);
    let overrides_active = hud_overridden || scene_overridden || black_floor_overridden;
    let coupled_paper_white = coupled_paper_white(doc).and_then(|value| u32::try_from(value).ok());

    let mut notes = Vec::new();
    if !enabled {
        notes.push(
            "HDR output is currently off. These controls will matter after you enable HDR.".into(),
        );
    }
    if overrides_active {
        notes.push(format!(
            "Startup overrides are active: HUD {hud_paper_white} nits, scene {scene_paper_white} nits, black floor {black_floor:.3}. LMB reads these at the next launch."
        ));
    } else if let Some(coupled) = coupled_paper_white {
        notes.push(format!(
            "No HDR startup overrides are set. LMB's coupled display.hdr_paper_white value of {coupled} nits applies to both HUD and scene; editing either luminance here pins explicit values."
        ));
    } else {
        notes.push(format!(
            "No HDR startup overrides are set. LMB falls back to HUD {} nits and scene {} nits; Sobia uses explicit startup overrides when you edit them.",
            hud_fallback(doc),
            scene_fallback(doc)
        ));
    }
    if overrides_active && let Some(coupled) = coupled_paper_white {
        notes.push(format!(
            "The coupled display.hdr_paper_white value is {coupled} nits. Sobia's startup overrides take priority at launch. Changing Paper White in F10 can still recouple HUD and scene for that session."
        ));
    } else {
        notes.push("Changing HDR Paper White in F10 can recouple HUD and scene for that session; Sobia's pinned startup values are restored at the next launch.".into());
    }

    HdrSummary {
        enabled,
        tonemap,
        tonemap_label,
        peak_nits,
        hud_paper_white,
        scene_paper_white,
        black_floor,
        hud_overridden,
        scene_overridden,
        black_floor_overridden,
        overrides_active,
        coupled_paper_white,
        notes,
    }
}

#[cfg(test)]
pub(crate) fn all_editable_fields() -> Vec<FieldRef> {
    let mut fields: Vec<FieldRef> = REGISTRY
        .iter()
        .filter(|def| registry_setting_included(def))
        .map(FieldRef::Registry)
        .collect();
    fields.extend(RAW_BLOCK_REGISTRY.iter().map(FieldRef::Raw));
    fields.extend(HdrField::ALL.into_iter().map(FieldRef::Hdr));
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SettingKind;

    #[test]
    fn every_editable_field_has_one_complete_normalizable_view() {
        let doc = LmbDoc::new();
        let (pages, _, _, _) = build_pages(&doc, true);
        let views: Vec<&SettingView> = pages
            .iter()
            .flat_map(|page| &page.sections)
            .flat_map(|section| &section.settings)
            .collect();
        let fields = all_editable_fields();
        assert_eq!(
            views.len(),
            fields.len(),
            "catalog and field definitions drifted"
        );

        let mut ids = BTreeSet::new();
        for field in fields {
            let id = field.id();
            assert!(ids.insert(id.clone()), "duplicate setting id {id}");
            let view = views
                .iter()
                .find(|view| view.id == id)
                .unwrap_or_else(|| panic!("missing view for {id}"));
            assert!(view.editable, "{id} should be editable on a supported file");
            assert_ne!(view.kind, SettingKind::ReadOnly);
            if view.value != Value::Null {
                normalize_input(field, &view.value).unwrap_or_else(|error| {
                    panic!("{id} current value failed validation: {error}")
                });
            }
            if view.baseline != Value::Null {
                normalize_input(field, &view.baseline)
                    .unwrap_or_else(|error| panic!("{id} baseline failed validation: {error}"));
            }
            if view.kind == SettingKind::Select {
                assert!(
                    !view.options.is_empty(),
                    "{id} has a select with no choices"
                );
            }
            if matches!(view.kind, SettingKind::Integer | SettingKind::Float) {
                let min = view.min.expect("numeric minimum");
                let max = view.max.expect("numeric maximum");
                let step = view.step.expect("numeric step");
                assert!(min <= max && step > 0.0, "bad bounds for {id}");
            }
        }
    }

    #[test]
    fn control_preset_options_match_lmbs_real_choices_including_vodka() {
        let doc = LmbDoc::new();
        let (pages, _, _, _) = build_pages(&doc, true);
        let view = pages
            .iter()
            .flat_map(|page| &page.sections)
            .flat_map(|section| &section.settings)
            .find(|setting| setting.id == "controls.preset")
            .unwrap();
        let values: Vec<&str> = view
            .options
            .iter()
            .map(|option| option.value.as_str())
            .collect();
        assert_eq!(values, ["default", "classic", "vodka", "custom"]);
    }
}
