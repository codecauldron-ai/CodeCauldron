use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TechStack {
    pub language: String,
    pub framework: String,
    pub versions: BTreeMap<String, String>,
    pub package_manager: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCommands {
    pub install: String,
    pub dev: String,
    pub build: String,
    pub test: String,
    pub lint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuleSummary {
    pub file: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommitSummary {
    pub hash: String,
    pub summary: String,
    pub time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    pub branch: String,
    pub recent_commits: Vec<CommitSummary>,
    pub dirty_files: Vec<String>,
    pub diff_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SymbolRef {
    pub name: String,
    pub kind: String,
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanIssue {
    pub code: String,
    pub message: String,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanStats {
    pub seen: usize,
    pub indexed: usize,
    pub skipped: usize,
    pub bytes: u64,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectContextCard {
    pub project_path: String,
    pub tech_stack: TechStack,
    pub commands: ProjectCommands,
    pub rules: Vec<RuleSummary>,
    pub git_status: GitStatus,
    pub directory_digest: String,
    pub key_files: Vec<String>,
    pub symbols: Vec<SymbolRef>,
    pub indexed_at: String,
    pub index_version: u32,
    pub index_generation: i64,
    pub scan_id: String,
    pub scan_stats: ScanStats,
    pub issues: Vec<ScanIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContextSnapshot {
    pub context_version_id: String,
    pub card: ProjectContextCard,
    pub redactions: Vec<RedactionNotice>,
}

impl ProjectContextCard {
    pub fn empty(project_path: impl Into<String>) -> Self {
        Self {
            project_path: project_path.into(),
            tech_stack: TechStack::default(),
            commands: ProjectCommands::default(),
            rules: Vec::new(),
            git_status: GitStatus::default(),
            directory_digest: String::new(),
            key_files: Vec::new(),
            symbols: Vec::new(),
            indexed_at: chrono::Utc::now().to_rfc3339(),
            index_version: 2,
            index_generation: 0,
            scan_id: String::new(),
            scan_stats: ScanStats::default(),
            issues: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IndexedFile {
    #[serde(skip_serializing, default)]
    pub absolute_path: String,
    pub relative_path: String,
    pub size_bytes: u64,
    pub mtime_ns: i128,
    pub sha256: String,
    pub language: String,
    pub safe_excerpt: String,
    pub symbols: Vec<SymbolRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RedactionNotice {
    pub relative_path: String,
    pub line: usize,
    pub kind: String,
    pub placeholder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Citation {
    pub relative_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub symbol: Option<String>,
    pub excerpt: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum SectionKey {
    Goal,
    Background,
    Requirements,
    Constraints,
    Acceptance,
    Workflow,
}

impl SectionKey {
    pub const ALL: [SectionKey; 6] = [
        SectionKey::Goal,
        SectionKey::Background,
        SectionKey::Requirements,
        SectionKey::Constraints,
        SectionKey::Acceptance,
        SectionKey::Workflow,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            SectionKey::Goal => "goal",
            SectionKey::Background => "background",
            SectionKey::Requirements => "requirements",
            SectionKey::Constraints => "constraints",
            SectionKey::Acceptance => "acceptance",
            SectionKey::Workflow => "workflow",
        }
    }

    pub fn title_zh(&self) -> &'static str {
        match self {
            SectionKey::Goal => "目标",
            SectionKey::Background => "背景与现状",
            SectionKey::Requirements => "具体要求",
            SectionKey::Constraints => "约束与边界",
            SectionKey::Acceptance => "验收标准",
            SectionKey::Workflow => "工作方式",
        }
    }

    pub fn title_en(&self) -> &'static str {
        match self {
            SectionKey::Goal => "Goal",
            SectionKey::Background => "Background and Current State",
            SectionKey::Requirements => "Requirements",
            SectionKey::Constraints => "Constraints and Boundaries",
            SectionKey::Acceptance => "Acceptance Criteria",
            SectionKey::Workflow => "Working Agreement",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "goal" => Some(SectionKey::Goal),
            "background" => Some(SectionKey::Background),
            "requirements" => Some(SectionKey::Requirements),
            "constraints" => Some(SectionKey::Constraints),
            "acceptance" => Some(SectionKey::Acceptance),
            "workflow" => Some(SectionKey::Workflow),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PromptSectionValue {
    pub key: String,
    pub title: String,
    pub body: String,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QualityScore {
    pub goal_clarity: u8,
    pub context_sufficiency: u8,
    pub constraint_completeness: u8,
    pub acceptance_testability: u8,
    pub total: u8,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UsageSummary {
    pub kind: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub estimated_cost: Option<f64>,
    pub currency: Option<String>,
    pub latency_ms: u64,
}

impl Default for UsageSummary {
    fn default() -> Self {
        Self {
            kind: "offline".into(),
            input_tokens: 0,
            output_tokens: 0,
            estimated_cost: None,
            currency: None,
            latency_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GenerateRequest {
    pub original_request: String,
    pub project_path: String,
    pub heat: String,
    #[serde(default)]
    pub skill_ids: Vec<String>,
    #[serde(default)]
    pub excluded_skill_ids: Vec<String>,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default = "default_top_k")]
    pub top_k: usize,
    #[serde(default)]
    pub locked_sections: Vec<String>,
    #[serde(default)]
    pub edited_sections: BTreeMap<String, String>,
}

fn default_top_k() -> usize {
    8
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenerateResult {
    pub generation_id: String,
    pub prompt: String,
    pub sections: Vec<PromptSectionValue>,
    pub score: QualityScore,
    pub citations: Vec<Citation>,
    pub redactions: Vec<RedactionNotice>,
    pub usage: UsageSummary,
    pub warnings: Vec<String>,
    pub change_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub canonical_path: String,
    pub pinned: bool,
    pub last_opened_at: String,
    pub index_generation: i64,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SaveGenerationInput {
    pub original_request: String,
    pub context_version_id: Option<String>,
    pub prompt_text: String,
    pub heat: String,
    pub status: String,
    pub model_id: Option<String>,
    pub model_label: Option<String>,
    pub usage_kind: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub latency_ms: i64,
    pub estimated_cost: Option<f64>,
    pub sections: Vec<PromptSectionValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenerationRecord {
    pub id: String,
    pub project_id: String,
    pub project_name: String,
    pub original_request: String,
    pub prompt_text: String,
    pub heat: String,
    pub model_label: Option<String>,
    pub usage_kind: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub latency_ms: i64,
    pub estimated_cost: Option<f64>,
    pub created_at: String,
    pub favorite: bool,
    pub sections: Vec<PromptSectionValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryFilter {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub favorite_only: bool,
    #[serde(default)]
    pub heat: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default = "default_history_limit")]
    pub limit: usize,
    #[serde(default)]
    pub offset: usize,
}

fn default_history_limit() -> usize {
    50
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UsageBucket {
    pub bucket: String,
    pub model_label: String,
    pub requests: i64,
    pub successes: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub average_duration_ms: f64,
    pub estimated_cost: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: String,
    pub kind: String,
    pub preset: Option<String>,
    pub display_name: String,
    pub base_url: String,
    pub model_name: String,
    pub keyring_account: Option<String>,
    pub enabled: bool,
    pub priority: i64,
    pub timeout_ms: i64,
    pub max_retries: i64,
    pub input_cost_per_million: Option<f64>,
    pub output_cost_per_million: Option<f64>,
    pub currency: Option<String>,
    pub created_at: String,
    pub has_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub scenarios: Vec<String>,
    pub instruction: String,
    pub source: String,
    pub source_revision: Option<String>,
    pub license: String,
    pub version: String,
    pub enabled: bool,
    pub priority: i64,
    pub builtin: bool,
    pub content_hash: String,
}

