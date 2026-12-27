use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct InstallInfo {
    pub root: String,
    pub version: Option<String>,
    pub supported_contract: String,
    pub supported: bool,
    pub is_lmb: bool,
    pub launcher_present: bool,
    pub config_present: bool,
    pub release_manifest_present: bool,
    pub read_only_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaselineInfo {
    pub preset_id: Option<String>,
    pub preset_name: String,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeView {
    pub id: String,
    pub severity: String,
    pub title: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingKind {
    Boolean,
    Select,
    Integer,
    Float,
    Text,
    ReadOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApplyWhen {
    Live,
    FrameReset,
    Restart,
    NextLaunch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingView {
    pub id: String,
    pub path: Vec<String>,
    pub label: String,
    pub description: String,
    pub kind: SettingKind,
    pub value: Value,
    pub baseline: Value,
    pub modified: bool,
    pub editable: bool,
    pub unit: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub options: Vec<SettingOption>,
    pub when: Option<ApplyWhen>,
    pub source: String,
    pub preset_owned: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingSection {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub settings: Vec<SettingView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPage {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub sections: Vec<SettingSection>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct HdrSummary {
    pub enabled: bool,
    pub tonemap: String,
    pub tonemap_label: String,
    pub peak_nits: u32,
    pub hud_paper_white: u32,
    pub scene_paper_white: u32,
    pub black_floor: f64,
    pub hud_overridden: bool,
    pub scene_overridden: bool,
    pub black_floor_overridden: bool,
    pub overrides_active: bool,
    pub coupled_paper_white: Option<u32>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub install: InstallInfo,
    pub revision: String,
    pub editable: bool,
    pub read_only_reason: Option<String>,
    pub locked: bool,
    pub baseline: BaselineInfo,
    pub pages: Vec<SettingsPage>,
    pub changed_count: usize,
    pub hdr: HdrSummary,
    pub notices: Vec<NoticeView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileImportPreview {
    pub name: String,
    pub setting_count: usize,
    pub stripped_keys: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileExport {
    pub suggested_file_name: String,
    pub contents: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingChange {
    pub path: Vec<String>,
    /// `None` removes the key, returning it to LMB's inherited/default value.
    pub value: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPlan {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub hidden: bool,
}
