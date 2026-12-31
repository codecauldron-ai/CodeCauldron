use cc_core::{
    ContextSnapshot, GenerationRecord, ProjectSummary, ProviderConfig, SkillRecord,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ShortcutMap {
    pub summon: String,
    pub quick: String,
    pub standard: String,
    pub deep: String,
    pub copy: String,
    pub inject: String,
    pub close: String,
}

impl Default for ShortcutMap {
    fn default() -> Self {
        Self {
            summon: "Alt+E".into(),
            quick: "Alt+1".into(),
            standard: "Alt+2".into(),
            deep: "Alt+3".into(),
            copy: "Alt+C".into(),
            inject: "Alt+Enter".into(),
            close: "Esc".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct AppSettings {
    pub locale: String,
    pub shortcuts: ShortcutMap,
    pub top_k: usize,
    pub onboarding_complete: bool,
    pub agent_command: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            locale: "zh-CN".into(),
            shortcuts: ShortcutMap::default(),
            top_k: 8,
            onboarding_complete: false,
            agent_command: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub mode: String,
    pub projects: Vec<ProjectSummary>,
    pub active_project: Option<ProjectSummary>,
    pub context: Option<ContextSnapshot>,
    pub skills: Vec<SkillRecord>,
    pub providers: Vec<ProviderConfig>,
    pub history: Vec<GenerationRecord>,
    pub settings: AppSettings,
    pub target_title: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFile {
    pub filename: String,
    pub content: String,
    pub saved_path: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaDetection {
    pub available: bool,
    pub models: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InjectionResult {
    pub outcome: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundProjectDetection {
    pub project_id: Option<String>,
    pub title: Option<String>,
    pub process_name: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSkillMetadata {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub scenarios: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentPreview {
    pub request_id: String,
    pub executable: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub digest: String,
    pub display: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentFinished {
    pub exit_code: i32,
    pub duration_ms: u64,
    pub output: String,
    pub cancelled: bool,
}

