use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use cc_core::model_gateway;
use cc_core::redactor::redact_text;
use cc_core::scanner::canonical_project_path;
use cc_core::{
    CcError, CcResult, ContextSnapshot, GenerateRequest, GenerateResult, GenerationRecord,
    HistoryFilter, ProjectContextCard, ProjectSummary, PromptSectionValue, ProviderConfig,
    SkillRecord, UsageBucket,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

use crate::dto::{
    AgentFinished, AgentPreview, AppSettings, BootstrapPayload, ExportFile,
    ForegroundProjectDetection, InjectionResult, OllamaDetection,
    ProviderTestResult as DtoProviderTestResult, SaveSkillMetadata,
};
use crate::state::{
    active_project_id, load_settings, lock_error, providers_with_key_status,
    save_settings as persist_settings, set_active_project_id, validate_settings, AppState,
    PendingAgent,
};

const HISTORY_PAGE_SIZE: usize = 50;
const AGENT_REQUEST_TTL_MS: u64 = 10 * 60 * 1_000;
const AGENT_OUTPUT_LIMIT: usize = 1024 * 1024;
const ORB_REQUEST_LIMIT_CHARS: usize = 2000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrbContext {
    pub project_name: Option<String>,
    pub model_name: Option<String>,
    pub locale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrbPromptEvent {
    pub request: String,
    pub heat: String,
    pub auto_generate: bool,
}

fn validate_orb_prompt(request: &str, heat: &str) -> CcResult<String> {
    let request = request.trim().to_string();
    if request.is_empty() {
        return Err(CcError::validation("先告诉灵球要改什么"));
    }
    if request.chars().count() > ORB_REQUEST_LIMIT_CHARS {
        return Err(CcError::validation(format!(
            "灵球单次请求不能超过 {ORB_REQUEST_LIMIT_CHARS} 个字符"
        )));
    }
    if !matches!(heat, "quick" | "standard" | "deep") {
        return Err(CcError::validation("无法识别火候档位"));
    }
    Ok(request)
}

#[tauri::command]
pub async fn initialize_app(state: State<'_, AppState>) -> CcResult<BootstrapPayload> {
    let state = state.inner().clone();
    load_bootstrap(&state)
}

fn load_bootstrap(state: &AppState) -> CcResult<BootstrapPayload> {
    let db = state.database()?;
    let projects = db.list_recent_projects(10)?;
    let active_id = active_project_id(&db)?;
    let active_project = active_id
        .as_deref()
        .and_then(|id| db.get_project(id).ok())
        .or_else(|| projects.first().cloned());
    if let Some(project) = &active_project {
        set_active_project_id(&db, &project.id)?;
    }
    let context = active_project
        .as_ref()
        .map(|project| db.get_latest_context(&project.id))
        .transpose()?
        .flatten();
    let skills = db.list_skills()?;
    let providers = providers_with_key_status(&db, &state.vault)?;
    let history = db.search_generations(&HistoryFilter {
        limit: HISTORY_PAGE_SIZE,
        ..HistoryFilter::default()
    })?;
    let settings = load_settings(&db)?;
    let target_title = state
        .target_identity()?
        .map(|identity| identity.display_name());
    let warnings = state
        .startup_warnings
        .lock()
        .map(|warnings| warnings.clone())
        .unwrap_or_default();
    Ok(BootstrapPayload {
        mode: "desktop".into(),
        projects,
        active_project,
        context,
        skills,
        providers,
        history,
        settings,
        target_title,
        warnings,
    })
}

#[tauri::command]
pub async fn register_project(
    state: State<'_, AppState>,
    path: String,
    name: Option<String>,
) -> CcResult<ProjectSummary> {
    let state = state.inner().clone();
    let _ = name;
    tauri::async_runtime::spawn_blocking(move || register_project_impl(&state, &path, name))
        .await
        .map_err(|error| CcError::new("TASK_FAILED", format!("项目登记任务失败: {error}")))?
}

fn register_project_impl(
    state: &AppState,
    path: &str,
    name: Option<String>,
) -> CcResult<ProjectSummary> {
    let canonical = canonical_project_path(path)?
        .to_string_lossy()
        .to_string();
    let mut db = state.database()?;
    if db.get_project_by_path(&canonical)?.is_none() {
        let projects = db.list_recent_projects(10)?;
        if projects.len() >= 10 {
            let oldest_unpinned = projects.iter().rev().find(|project| !project.pinned);
            let Some(victim) = oldest_unpinned else {
                return Err(CcError::new(
                    "PROJECT_LIMIT_REACHED",
                    "最近项目已满 10 条且全部置顶，请先取消置顶或删除一条",
                ));
            };
            db.remove_project(&victim.id)?;
        }
    }
    let project = db.register_project(&canonical, name.as_deref().unwrap_or_default())?;
    set_active_project_id(&db, &project.id)?;
    Ok(project)
}

#[tauri::command]
pub async fn get_context(
    state: State<'_, AppState>,
    project_id: String,
) -> CcResult<Option<ContextSnapshot>> {
    state.database()?.get_latest_context(&project_id)
}

#[tauri::command]
pub async fn refresh_project(
    state: State<'_, AppState>,
    project_id: String,
) -> CcResult<ContextSnapshot> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let start = {
            let mut db = state.database()?;
            db.start_project_refresh(&project_id)?
        };
        let scan = match cc_core::scanner::scan_project(
            Path::new(&start.project_path),
            &start.scan_id,
            start.generation,
        ) {
            Ok(scan) => scan,
            Err(error) => {
                if let Ok(mut db) = state.database() {
                    let _ = db.abandon_project_refresh(&start.scan_id);
                }
                return Err(error);
            }
        };
        let snapshot = {
            let mut db = state.database()?;
            let snapshot = db.finish_project_refresh(&project_id, &start.scan_id, scan)?;
            set_active_project_id(&db, &project_id)?;
            snapshot
        };
        Ok(snapshot)
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("项目扫描任务失败: {error}")))?
}

#[tauri::command]
pub async fn save_context(
    state: State<'_, AppState>,
    project_id: String,
    mut card: ProjectContextCard,
) -> CcResult<()> {
    let db = state.database()?;
    let project = db.get_project(&project_id)?;
    card.project_path = project.canonical_path;
    let serialized = serde_json::to_string(&card)
        .map_err(|error| CcError::new("CONTEXT_SERIALIZE", format!("无法序列化上下文卡: {error}")))?;
    let redacted = redact_text("context-card.json", &serialized);
    let safe_card: ProjectContextCard = serde_json::from_str(&redacted.text)
        .map_err(|_| CcError::new("CONTEXT_INVALID", "脱敏后的上下文卡无法解析，请检查手动编辑内容"))?;
    db.update_latest_context(&project_id, &safe_card)
}

#[tauri::command]
pub async fn remove_project(state: State<'_, AppState>, project_id: String) -> CcResult<()> {
    let mut db = state.database()?;
    db.remove_project(&project_id)?;
    if active_project_id(&db)?.as_deref() == Some(project_id.as_str()) {
        db.set_setting(crate::state::ACTIVE_PROJECT_KEY, "")?;
    }
    Ok(())
}

#[tauri::command]
pub async fn set_project_pinned(
    state: State<'_, AppState>,
    project_id: String,
    pinned: bool,
) -> CcResult<()> {
    state.database()?.set_project_pinned(&project_id, pinned)
}

#[tauri::command]
pub async fn touch_project(state: State<'_, AppState>, project_id: String) -> CcResult<()> {
    let db = state.database()?;
    db.touch_project(&project_id)?;
    set_active_project_id(&db, &project_id)
}

#[tauri::command]
pub async fn detect_foreground_project(
    state: State<'_, AppState>,
) -> CcResult<ForegroundProjectDetection> {
    let state = state.inner().clone();
    let target = state.target_identity()?;
    let Some(target) = target else {
        return Ok(ForegroundProjectDetection {
            project_id: None,
            title: None,
            process_name: None,
            reason: "no_target".into(),
        });
    };
    let title = target.title.clone();
    let process_name = executable_name(&target.process_path);
    let Some(is_editor) = is_supported_editor(&process_name) else {
        return Ok(ForegroundProjectDetection {
            project_id: None,
            title: Some(title),
            process_name: Some(process_name),
            reason: "not_editor".into(),
        });
    };
    if !is_editor {
        return Ok(ForegroundProjectDetection {
            project_id: None,
            title: Some(title),
            process_name: Some(process_name),
            reason: "not_editor".into(),
        });
    }
    let projects = state.database()?.list_recent_projects(10)?;
    let title_lower = title.to_lowercase();
    let mut matches = projects
        .into_iter()
        .filter(|project| project_matches_title(project, &title_lower))
        .collect::<Vec<_>>();
    let reason = match matches.len() {
        0 => "no_unique_match",
        1 => {
            return Ok(ForegroundProjectDetection {
                project_id: Some(matches.remove(0).id),
                title: Some(title),
                process_name: Some(process_name),
                reason: "matched".into(),
            });
        }
        _ => "ambiguous",
    };
    Ok(ForegroundProjectDetection {
        project_id: None,
        title: Some(title),
        process_name: Some(process_name),
        reason: reason.into(),
    })
}

fn executable_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(path)
        .to_string()
}

fn is_supported_editor(process_name: &str) -> Option<bool> {
    let stem = process_name
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_ascii_lowercase();
    let known = matches!(
        stem.as_str(),
        "code"
            | "code - insiders"
            | "cursor"
            | "windsurf"
            | "kiro"
            | "devin"
            | "vscodium"
            | "idea64"
            | "pycharm64"
            | "webstorm64"
            | "goland64"
            | "rider64"
            | "clion64"
            | "studio64"
            | "sublime_text"
    );
    Some(known)
}

fn project_matches_title(project: &ProjectSummary, title_lower: &str) -> bool {
    let path_lower = project.canonical_path.to_lowercase();
    if title_lower.contains(&path_lower) {
        return true;
    }
    let name = project.name.trim().to_lowercase();
    if name.is_empty() {
        return false;
    }
    title_lower
        .split(['-', '|', '[', ']', '(', ')'])
        .map(str::trim)
        .any(|segment| segment == name)
        || title_lower.contains(&format!("{name} "))
        || title_lower.contains(&format!(" {name}"))
}

#[tauri::command]
pub async fn generate_prompt(
    app: AppHandle,
    state: State<'_, AppState>,
    request: GenerateRequest,
) -> CcResult<GenerateResult> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::generation::generate_prompt(&state, request, Some(&app))
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("提示词生成任务失败: {error}")))?
}

#[tauri::command]
pub async fn set_skill_enabled(
    state: State<'_, AppState>,
    skill_id: String,
    enabled: bool,
) -> CcResult<()> {
    state.database()?.set_skill_enabled(&skill_id, enabled)
}

#[tauri::command]
pub async fn delete_skill(state: State<'_, AppState>, skill_id: String) -> CcResult<()> {
    state.database()?.delete_imported_skill(&skill_id)
}

#[tauri::command]
pub async fn reorder_skills(
    state: State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> CcResult<()> {
    state.database()?.reorder_skills(&ordered_ids)
}

#[tauri::command]
pub async fn save_generation_as_skill(
    state: State<'_, AppState>,
    generation_id: String,
    metadata: SaveSkillMetadata,
) -> CcResult<String> {
    state.database()?.save_generation_as_skill(
        &generation_id,
        &metadata.name,
        &metadata.description,
        &metadata.triggers,
        &metadata.scenarios,
    )
}

#[tauri::command]
pub async fn import_skill_folder(
    state: State<'_, AppState>,
    path: String,
) -> CcResult<SkillRecord> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let record = crate::skill_import::import_local_folder(&path)?;
        persist_imported_skill(&state, record)
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("丹方导入任务失败: {error}")))?
}

#[tauri::command]
pub async fn import_skill_github(
    state: State<'_, AppState>,
    url: String,
    revision: Option<String>,
    prefer: Option<String>,
    progress: Channel<crate::skill_import::SkillImportStage>,
) -> CcResult<SkillRecord> {
    let state = state.inner().clone();
    let import_key = crate::skill_import::github_repo_key(&url)?;
    let import_lease = state.try_acquire_skill_import(&import_key)?;
    let deadline = tokio::time::Instant::now() + crate::skill_import::GITHUB_IMPORT_TIMEOUT;
    let record = tokio::time::timeout_at(
        deadline,
        crate::skill_import::import_github(
            &url,
            revision.as_deref(),
            prefer.as_deref(),
            |stage| {
                let _ = progress.send(stage);
            },
        )
    )
    .await
    .map_err(|_| crate::skill_import::import_timeout_error())??;

    let state_for_persist = state.clone();
    let persistence = tauri::async_runtime::spawn_blocking(move || {
        let _import_lease = import_lease;
        persist_imported_skill_until(&state_for_persist, record, Some(deadline))
    });
    tokio::time::timeout_at(deadline, persistence)
        .await
        .map_err(|_| crate::skill_import::import_timeout_error())?
        .map_err(|error| CcError::new("TASK_FAILED", format!("GitHub 丹方导入任务失败: {error}")))?
}

fn persist_imported_skill(state: &AppState, record: SkillRecord) -> CcResult<SkillRecord> {
    persist_imported_skill_until(state, record, None)
}

fn persist_imported_skill_until(
    state: &AppState,
    record: SkillRecord,
    deadline: Option<tokio::time::Instant>,
) -> CcResult<SkillRecord> {
    crate::skill_import::ensure_import_deadline(deadline)?;
    let db = state.database()?;
    let skills = db.list_skills()?;
    crate::skill_import::ensure_import_deadline(deadline)?;
    if let Some(existing) = skills
        .iter()
        .find(|skill| skill.content_hash == record.content_hash)
    {
        return Err(CcError::new(
            "DUPLICATE_SKILL",
            format!("相同内容已作为丹方“{}”导入", existing.name),
        ));
    }
    if let Some(existing) = skills.iter().find(|skill| skill.id == record.id) {
        return Err(CcError::new(
            "SKILL_ID_CONFLICT",
            format!("丹方 ID 已存在：{}", existing.id),
        ));
    }
    crate::skill_import::ensure_import_deadline(deadline)?;
    db.upsert_skill(&record)?;
    Ok(record)
}

#[tauri::command]
pub async fn save_provider(
    state: State<'_, AppState>,
    mut provider: ProviderConfig,
    api_key: Option<String>,
) -> CcResult<ProviderConfig> {
    validate_provider(&mut provider)?;
    let state = state.inner().clone();
    let (existing, previous_secret, wrote_secret) = {
        let db = state.database()?;
        let existing = db
            .list_providers()?
            .into_iter()
            .find(|item| item.id == provider.id);
        let account = provider.keyring_account.clone();
        let provided_key = api_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let mut previous_secret = None;
        let mut wrote_secret = false;
        if provider.kind != "ollama"
            && let (Some(account), Some(secret)) = (account.as_deref(), provided_key)
        {
            previous_secret = state.vault.get(account)?;
            state.vault.set(account, secret)?;
            wrote_secret = true;
        }
        (existing, previous_secret, wrote_secret)
    };

    let save_result = state.database()?.save_provider(&provider);
    if let Err(error) = save_result {
        if wrote_secret
            && let Some(account) = provider.keyring_account.as_deref()
        {
            if let Some(previous) = previous_secret.as_deref() {
                let _ = state.vault.set(account, previous);
            } else {
                let _ = state.vault.delete(account);
            }
        }
        return Err(error);
    }

    if let Some(existing) = existing
        && existing.keyring_account.is_some()
        && existing.keyring_account != provider.keyring_account
        && let Some(old_account) = existing.keyring_account.as_deref()
    {
        state.vault.delete(old_account)?;
    }
    let mut saved = provider;
    crate::state::provider_with_key_status(&mut saved, &state.vault);
    Ok(saved)
}

fn validate_provider(provider: &mut ProviderConfig) -> CcResult<()> {
    if provider.id.trim().is_empty() {
        provider.id = format!("provider-{}", Uuid::new_v4());
    }
    if provider.id.len() > 100
        || !provider
            .id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        return Err(CcError::validation("模型配置 ID 只能包含字母、数字、短横线和下划线"));
    }
    if provider.display_name.trim().is_empty() || provider.display_name.chars().count() > 120 {
        return Err(CcError::validation("模型显示名称不能为空且不能超过 120 个字符"));
    }
    if provider.model_name.trim().is_empty() || provider.model_name.chars().count() > 200 {
        return Err(CcError::validation("模型名不能为空且不能超过 200 个字符"));
    }
    if provider.base_url.chars().count() > 2_000 {
        return Err(CcError::validation("模型 Base URL 过长"));
    }
    let parsed_url = model_gateway::validate_base_url(&provider.kind, &provider.base_url)?;
    if !matches!(
        provider.preset.as_deref(),
        None | Some("openai" | "deepseek" | "custom")
    ) {
        return Err(CcError::validation("不支持的模型预设"));
    }
    if !(1_000..=180_000).contains(&provider.timeout_ms) {
        return Err(CcError::validation("模型超时必须介于 1000 和 180000 毫秒"));
    }
    if !(0..=5).contains(&provider.max_retries) {
        return Err(CcError::validation("模型重试次数必须介于 0 和 5"));
    }
    if !(0..=1_000_000).contains(&provider.priority) {
        return Err(CcError::validation("模型优先级必须介于 0 和 1000000"));
    }
    if provider
        .input_cost_per_million
        .is_some_and(|value| !value.is_finite() || value < 0.0)
        || provider
            .output_cost_per_million
            .is_some_and(|value| !value.is_finite() || value < 0.0)
    {
        return Err(CcError::validation("模型单价必须是非负有限数字"));
    }
    if let Some(currency) = provider.currency.as_deref()
        && !matches!(currency, "USD" | "CNY")
    {
        return Err(CcError::validation("费用币种仅支持 USD 或 CNY"));
    }
    if provider.kind == "ollama" {
        let host = parsed_url.host_str().unwrap_or_default();
        if !matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]") {
            return Err(CcError::validation("Ollama 仅允许本机 localhost、127.0.0.1 或 ::1 地址"));
        }
        provider.keyring_account = None;
        provider.input_cost_per_million = None;
        provider.output_cost_per_million = None;
        provider.currency = None;
        provider.has_key = false;
    } else {
        provider.keyring_account = Some(provider.id.clone());
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_provider(
    state: State<'_, AppState>,
    provider_id: String,
) -> CcResult<()> {
    let state = state.inner().clone();
    let provider = state
        .database()?
        .list_providers()?
        .into_iter()
        .find(|provider| provider.id == provider_id)
        .ok_or_else(|| CcError::not_found("未找到模型配置"))?;
    if let Some(account) = provider.keyring_account.as_deref() {
        state.vault.delete(account)?;
    }
    state.database()?.delete_provider(&provider_id)
}

#[tauri::command]
pub async fn detect_ollama() -> CcResult<OllamaDetection> {
    tauri::async_runtime::spawn_blocking(|| match model_gateway::list_ollama_models(
        "http://127.0.0.1:11434",
    ) {
        Ok(models) => OllamaDetection {
            available: true,
            message: if models.is_empty() {
                "Ollama is running but has no models".into()
            } else {
                format!("Ollama available with {} model(s)", models.len())
            },
            models,
        },
        Err(error) => OllamaDetection {
            available: false,
            models: Vec::new(),
            message: error.message,
        },
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("Ollama 检测任务失败: {error}")))
}

#[tauri::command]
pub async fn list_provider_models(
    kind: String,
    base_url: String,
    api_key: Option<String>,
) -> CcResult<Vec<model_gateway::RemoteModel>> {
    tauri::async_runtime::spawn_blocking(move || {
        model_gateway::list_provider_models(&kind, &base_url, api_key.as_deref())
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("模型列表任务失败: {error}")))?
}

#[tauri::command]
pub async fn test_provider(
    state: State<'_, AppState>,
    provider_id: String,
) -> CcResult<DtoProviderTestResult> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let provider = {
            let db = state.database()?;
            db.list_providers()?
                .into_iter()
                .find(|provider| provider.id == provider_id)
                .ok_or_else(|| CcError::not_found("未找到模型配置"))?
        };
        let key = provider
            .keyring_account
            .as_deref()
            .map(|account| state.vault.get(account))
            .transpose()?
            .flatten();
        let result = model_gateway::complete(
            &provider,
            key.as_deref(),
            "You are a connection test. Reply with OK only.",
            "Reply OK.",
            false,
        );
        Ok(match result {
            Ok(completion) => DtoProviderTestResult {
                ok: true,
                message: format!(
                    "Connected to {} in {} ms",
                    completion.model_name, completion.latency_ms
                ),
            },
            Err(error) => DtoProviderTestResult {
                ok: false,
                message: format!("{}: {}", error.code, truncate(&error.message, 280)),
            },
        })
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("模型连接测试任务失败: {error}")))?
}

#[tauri::command]
pub async fn search_history(
    state: State<'_, AppState>,
    filter: HistoryFilter,
) -> CcResult<Vec<GenerationRecord>> {
    state.database()?.search_generations(&filter)
}

#[tauri::command]
pub async fn get_generation(
    state: State<'_, AppState>,
    id: String,
) -> CcResult<GenerationRecord> {
    state.database()?.get_generation(&id)
}

#[tauri::command]
pub async fn toggle_favorite(state: State<'_, AppState>, id: String) -> CcResult<bool> {
    state.database()?.toggle_favorite(&id)
}

#[tauri::command]
pub async fn delete_generation(state: State<'_, AppState>, id: String) -> CcResult<()> {
    state.database()?.delete_generation(&id)
}

#[tauri::command]
pub async fn update_generation(
    state: State<'_, AppState>,
    id: String,
    prompt_text: String,
    sections: Vec<PromptSectionValue>,
) -> CcResult<()> {
    if prompt_text.len() > 512 * 1024 {
        return Err(CcError::validation("提示词超过 512 KiB 保存上限"));
    }
    if sections
        .iter()
        .any(|section| section.body.len() > 128 * 1024 || section.title.chars().count() > 120)
    {
        return Err(CcError::validation("单个提示词段落过长"));
    }
    state
        .database()?
        .update_generation(&id, &prompt_text, &sections)
}

#[tauri::command]
pub async fn export_generation(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    format: String,
) -> CcResult<ExportFile> {
    let content = state.database()?.export_generation(&id, &format)?;
    let extension = if format == "json" { "json" } else { "md" };
    let filter_name = if format == "json" { "JSON" } else { "Markdown" };
    let directory = dirs::download_dir()
        .map(|path| path.join("CodeCauldron"))
        .unwrap_or_else(|| state.data_dir.join("exports"));
    fs::create_dir_all(&directory)
        .map_err(|error| CcError::io("无法创建导出目录", error))?;
    let filename = format!(
        "codecauldron-{}-{}.{}",
        Utc::now().format("%Y%m%d-%H%M%S"),
        &Uuid::new_v4().simple().to_string()[..8],
        extension
    );
    let selected = app
        .dialog()
        .file()
        .set_title("保存 CodeCauldron 导出")
        .set_directory(&directory)
        .set_file_name(&filename)
        .add_filter(filter_name, &[extension])
        .blocking_save_file();
    let Some(selected) = selected else {
        return Ok(ExportFile {
            filename,
            content,
            saved_path: None,
            cancelled: true,
        });
    };
    let final_path = selected
        .into_path()
        .map_err(|error| CcError::new("EXPORT_PATH_INVALID", format!("导出路径无效: {error}")))?;
    write_export_atomically(&final_path, content.as_bytes())?;
    Ok(ExportFile {
        filename,
        content,
        saved_path: Some(final_path.to_string_lossy().to_string()),
        cancelled: false,
    })
}

fn write_export_atomically(path: &Path, content: &[u8]) -> CcResult<()> {
    let parent = path
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .ok_or_else(|| CcError::validation("导出路径缺少有效目录"))?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| CcError::io("无法创建导出临时文件", error))?;
    temporary
        .write_all(content)
        .map_err(|error| CcError::io("无法写入导出临时文件", error))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| CcError::io("无法同步导出临时文件", error))?;
    temporary
        .persist(path)
        .map_err(|error| CcError::io("无法保存导出文件", error.error))?;
    Ok(())
}

#[tauri::command]
pub async fn usage_summary(
    state: State<'_, AppState>,
    from: Option<String>,
    to: Option<String>,
    group_by: String,
) -> CcResult<Vec<UsageBucket>> {
    if !matches!(group_by.as_str(), "day" | "model") {
        return Err(CcError::validation("用量分组仅支持 day 或 model"));
    }
    state
        .database()?
        .usage_summary(from.as_deref(), to.as_deref(), &group_by)
}

#[tauri::command]
pub async fn get_setting(state: State<'_, AppState>, key: String) -> CcResult<Option<String>> {
    let db = state.database()?;
    let settings = load_settings(&db)?;
    Ok(match key.as_str() {
        "locale" => Some(settings.locale),
        "topK" => Some(settings.top_k.to_string()),
        "onboardingComplete" => Some(settings.onboarding_complete.to_string()),
        _ => None,
    })
}

#[tauri::command]
pub async fn set_setting(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> CcResult<()> {
    let db = state.database()?;
    let mut settings = load_settings(&db)?;
    match key.as_str() {
        "locale" if matches!(value.as_str(), "zh-CN" | "en-US") => settings.locale = value,
        "topK" => {
            let parsed = value
                .parse::<usize>()
                .map_err(|_| CcError::validation("Top-K 必须是整数"))?;
            if !(1..=100).contains(&parsed) {
                return Err(CcError::validation("Top-K 必须介于 1 和 100"));
            }
            settings.top_k = parsed;
        }
        "onboardingComplete" if matches!(value.as_str(), "true" | "false") => {
            settings.onboarding_complete = value == "true";
        }
        _ => return Err(CcError::validation("不支持或无效的设置键值")),
    }
    persist_settings(&db, &settings)
}

#[tauri::command]
pub async fn copy_text(text: String) -> CcResult<bool> {
    tauri::async_runtime::spawn_blocking(move || crate::platform::copy_to_clipboard(&text).is_ok())
        .await
        .map_err(|error| CcError::new("TASK_FAILED", format!("剪贴板任务失败: {error}")))
}

#[tauri::command]
pub async fn inject_prompt(
    state: State<'_, AppState>,
    text: String,
) -> CcResult<InjectionResult> {
    if text.trim().is_empty() {
        return Err(CcError::validation("没有可注入的提示词"));
    }
    let target = state.target_identity()?;
    tauri::async_runtime::spawn_blocking(move || crate::platform::inject_into_target(&text, target.as_ref()))
        .await
        .map_err(|error| CcError::new("TASK_FAILED", format!("注入任务失败: {error}")))
}

#[tauri::command]
pub async fn preview_agent_command(
    state: State<'_, AppState>,
    prompt: String,
) -> CcResult<AgentPreview> {
    if prompt.trim().is_empty() || prompt.len() > 512 * 1024 {
        return Err(CcError::validation("Agent 输入不能为空且不能超过 512 KiB"));
    }
    let state = state.inner().clone();
    let (settings, cwd) = {
        let db = state.database()?;
        let settings = load_settings(&db)?;
        let active_id = active_project_id(&db)?
            .filter(|id| !id.is_empty())
            .ok_or_else(|| CcError::new("NO_ACTIVE_PROJECT", "请先选择当前项目"))?;
        let project = db.get_project(&active_id)?;
        if !Path::new(&project.canonical_path).is_dir() {
            return Err(CcError::new("PROJECT_MISSING", "当前项目目录不存在"));
        }
        (settings, project.canonical_path)
    };
    let command_text = settings
        .agent_command
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            CcError::new(
                "AGENT_NOT_CONFIGURED",
                "尚未配置本机 Agent 启动命令，请先在设置中填写",
            )
        })?;
    if command_text.chars().count() > 2_000 {
        return Err(CcError::validation("Agent 启动命令不能超过 2000 个字符"));
    }
    let mut parts = shell_words::split(command_text)
        .map_err(|_| CcError::validation("Agent 启动命令的引号或转义无效"))?;
    if parts.is_empty() || parts.len() > 129 {
        return Err(CcError::validation("Agent 启动命令缺少可执行文件或参数过多"));
    }
    let executable = parts.remove(0);
    if executable.chars().count() > 500
        || parts.iter().any(|argument| argument.chars().count() > 2_000)
    {
        return Err(CcError::validation("Agent 启动命令中的路径或参数过长"));
    }
    if executable.contains(['\r', '\n', '\0'])
        || parts
            .iter()
            .any(|argument| argument.contains(['\r', '\n', '\0']))
    {
        return Err(CcError::validation("Agent 启动命令不能包含控制字符"));
    }
    let digest = agent_digest(&executable, &parts, &cwd, &prompt);
    let request_id = Uuid::new_v4().to_string();
    let display = std::iter::once(executable.as_str())
        .chain(parts.iter().map(String::as_str))
        .map(shell_words::quote)
        .collect::<Vec<_>>()
        .join(" ")
        + " < prompt (stdin)";
    let pending = PendingAgent {
        executable: executable.clone(),
        args: parts.clone(),
        cwd: cwd.clone(),
        prompt,
        digest: digest.clone(),
        created_at_ms: crate::state::now_ms(),
    };
    {
        let mut requests = state
            .pending_agents
            .lock()
            .map_err(|_| lock_error())?;
        let now = crate::state::now_ms();
        requests.retain(|_, request| now.saturating_sub(request.created_at_ms) <= AGENT_REQUEST_TTL_MS);
        if requests.len() >= 32
            && let Some(oldest) = requests
                .iter()
                .min_by_key(|(_, request)| request.created_at_ms)
                .map(|(id, _)| id.clone())
        {
            requests.remove(&oldest);
        }
        requests.insert(request_id.clone(), pending);
    }
    Ok(AgentPreview {
        request_id,
        executable,
        args: parts,
        cwd,
        digest,
        display: truncate(&display, 2_000),
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentOutputEvent {
    request_id: String,
    stream: &'static str,
    text: String,
}

#[tauri::command]
pub async fn run_agent(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    digest: String,
) -> CcResult<AgentFinished> {
    let state = state.inner().clone();
    let pending = {
        let mut requests = state
            .pending_agents
            .lock()
            .map_err(|_| lock_error())?;
        requests
            .remove(&request_id)
            .ok_or_else(|| CcError::new("AGENT_REQUEST_NOT_FOUND", "Agent 请求不存在或已使用，请重新预览"))?
    };
    if crate::state::now_ms().saturating_sub(pending.created_at_ms) > AGENT_REQUEST_TTL_MS {
        return Err(CcError::new("AGENT_REQUEST_EXPIRED", "Agent 确认已过期，请重新预览命令"));
    }
    if pending.digest != digest {
        return Err(CcError::new("AGENT_DIGEST_MISMATCH", "确认摘要不匹配，请重新预览命令"));
    }

    let running_agents = state.running_agents.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        {
            let mut running = running_agents.lock().map_err(|_| lock_error())?;
            if running.contains_key(&request_id) {
                return Err(CcError::new(
                    "AGENT_ALREADY_RUNNING",
                    "该 Agent 请求已在运行",
                ));
            }
            running.insert(request_id.clone(), cancel_flag.clone());
        }
        let _running_guard = RunningAgentGuard {
            running_agents: running_agents.clone(),
            request_id: request_id.clone(),
        };
        let mut child = Command::new(&pending.executable)
            .args(&pending.args)
            .current_dir(&pending.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| CcError::new("AGENT_SPAWN_FAILED", format!("无法启动 Agent: {error}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(pending.prompt.as_bytes());
            let _ = stdin.flush();
        }
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| CcError::new("AGENT_SPAWN_FAILED", "无法捕获 Agent 标准输出"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| CcError::new("AGENT_SPAWN_FAILED", "无法捕获 Agent 错误输出"))?;
        let stdout_app = app.clone();
        let stdout_id = request_id.clone();
        let stdout_thread = thread::spawn(move || {
            read_agent_stream(stdout, "stdout", &stdout_app, &stdout_id)
        });
        let stderr_app = app.clone();
        let stderr_id = request_id.clone();
        let stderr_thread = thread::spawn(move || {
            read_agent_stream(stderr, "stderr", &stderr_app, &stderr_id)
        });
        let (status, cancelled) = wait_for_child(&mut child, &cancel_flag)
            .map_err(|error| CcError::new("AGENT_WAIT_FAILED", format!("等待 Agent 退出失败: {error}")))?;
        if cancelled {
            return Ok(AgentFinished {
                exit_code: status.code().unwrap_or(-1),
                duration_ms: started.elapsed().as_millis() as u64,
                output: "[agent stopped by user]\n".into(),
                cancelled: true,
            });
        }
        let stdout_text = stdout_thread.join().unwrap_or_default();
        let stderr_text = stderr_thread.join().unwrap_or_default();
        let mut output = stdout_text;
        if !stderr_text.is_empty() {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            output.push_str("[stderr]\n");
            output.push_str(&stderr_text);
        }
        Ok(AgentFinished {
            exit_code: status.code().unwrap_or(-1),
            duration_ms: started.elapsed().as_millis() as u64,
            output: truncate(&output, AGENT_OUTPUT_LIMIT * 2),
            cancelled: false,
        })
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("Agent 执行任务失败: {error}")))?
}

#[tauri::command]
pub async fn cancel_agent(state: State<'_, AppState>, request_id: String) -> CcResult<bool> {
    let running = state.running_agents.lock().map_err(|_| lock_error())?;
    let Some(flag) = running.get(&request_id) else {
        return Ok(false);
    };
    flag.store(true, Ordering::SeqCst);
    Ok(true)
}

struct RunningAgentGuard {
    running_agents: Arc<std::sync::Mutex<HashMap<String, Arc<AtomicBool>>>>,
    request_id: String,
}

impl Drop for RunningAgentGuard {
    fn drop(&mut self) {
        if let Ok(mut running) = self.running_agents.lock() {
            running.remove(&self.request_id);
        }
    }
}

fn wait_for_child(child: &mut Child, cancel: &AtomicBool) -> std::io::Result<(ExitStatus, bool)> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok((status, false));
        }
        if cancel.load(Ordering::SeqCst) {
            match child.kill() {
                Ok(()) => {
                    let status = child.wait()?;
                    return Ok((status, true));
                }
                Err(error) => {
                    if let Some(status) = child.try_wait()? {
                        return Ok((status, false));
                    }
                    return Err(error);
                }
            }
        }
        thread::sleep(std::time::Duration::from_millis(25));
    }
}

fn read_agent_stream<R: Read>(
    mut reader: R,
    stream_name: &'static str,
    app: &AppHandle,
    request_id: &str,
) -> String {
    let mut collected = String::new();
    let mut truncated = false;
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                let text = String::from_utf8_lossy(&buffer[..count]).to_string();
                if collected.len() + text.len() <= AGENT_OUTPUT_LIMIT {
                    collected.push_str(&text);
                } else {
                    truncated = true;
                }
                let _ = app.emit(
                    "agent://output",
                    AgentOutputEvent {
                        request_id: request_id.to_string(),
                        stream: stream_name,
                        text,
                    },
                );
            }
        }
    }
    if truncated {
        collected.push_str("\n[output truncated]\n");
    }
    collected
}

fn agent_digest(executable: &str, args: &[String], cwd: &str, prompt: &str) -> String {
    let mut hasher = Sha256::new();
    for part in std::iter::once(executable)
        .chain(args.iter().map(String::as_str))
        .chain(std::iter::once(cwd))
        .chain(std::iter::once(prompt))
    {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hex::encode(hasher.finalize())
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> CcResult<()> {
    validate_settings(&settings)?;
    let state = state.inner().clone();
    let previous = {
        let db = state.database()?;
        load_settings(&db)?
    };
    let shortcut_changed = previous.shortcuts.summon != settings.shortcuts.summon;
    if shortcut_changed {
        crate::shortcuts::replace_summon_shortcut(&app, &state, &settings.shortcuts.summon)?;
    }
    let persisted = {
        let db = state.database()?;
        persist_settings(&db, &settings)
    };
    if persisted.is_err() && shortcut_changed {
        let _ = crate::shortcuts::replace_summon_shortcut(
            &app,
            &state,
            &previous.shortcuts.summon,
        );
    }
    persisted
}

#[tauri::command]
pub async fn clear_all_data(state: State<'_, AppState>) -> CcResult<()> {
    let state = state.inner().clone();
    let accounts = {
        let db = state.database()?;
        db.list_providers()?
            .into_iter()
            .filter_map(|provider| provider.keyring_account)
            .collect::<BTreeSet<_>>()
    };
    for account in accounts {
        state.vault.delete(&account)?;
    }
    state.database()?.clear_all_user_data()?;
    if let Ok(mut target) = state.target.lock() {
        *target = None;
    }
    Ok(())
}

#[tauri::command]
pub async fn hide_main_window(app: AppHandle) -> CcResult<()> {
    if let Some(window) = app.get_webview_window("main") {
        window
            .hide()
            .map_err(|error| CcError::new("WINDOW_HIDE_FAILED", format!("无法隐藏主窗口: {error}")))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn show_orb_window(app: AppHandle) -> CcResult<()> {
    crate::orb::show(&app)
}

#[tauri::command]
pub async fn hide_orb_window(app: AppHandle) -> CcResult<()> {
    crate::orb::hide(&app)
}

#[tauri::command]
pub async fn set_orb_window_expanded(app: AppHandle, expanded: bool) -> CcResult<()> {
    crate::orb::set_expanded(&app, expanded)
}

#[tauri::command]
pub async fn get_orb_context(state: State<'_, AppState>) -> CcResult<OrbContext> {
    let db = state.database()?;
    let active_id = active_project_id(&db)?;
    let project = active_id
        .as_deref()
        .and_then(|id| db.get_project(id).ok())
        .or_else(|| db.list_recent_projects(1).ok().and_then(|items| items.into_iter().next()));
    let model = db
        .list_providers()?
        .into_iter()
        .find(|provider| provider.enabled)
        .map(|provider| provider.display_name);
    let locale = load_settings(&db)
        .map(|settings| settings.locale)
        .unwrap_or_else(|_| "zh-CN".to_string());
    Ok(OrbContext {
        project_name: project.map(|item| {
            let name = item.name.trim();
            if name.is_empty() {
                item.canonical_path
            } else {
                name.to_string()
            }
        }),
        model_name: model,
        locale,
    })
}

#[tauri::command]
pub async fn send_orb_prompt(
    app: AppHandle,
    request: String,
    heat: String,
    auto_generate: bool,
) -> CcResult<()> {
    let request = validate_orb_prompt(&request, &heat)?;

    crate::orb::hide(&app)?;
    crate::shortcuts::show_main_window(&app);
    let main = app
        .get_webview_window("main")
        .ok_or_else(|| CcError::new("MAIN_WINDOW_MISSING", "码丹炉主窗口尚未创建"))?;
    main.emit(
        "orb://request",
        OrbPromptEvent {
            request,
            heat,
            auto_generate,
        },
    )
    .map_err(|error| CcError::new("ORB_EVENT_FAILED", format!("无法把灵球需求交回工作台: {error}")))
}

#[tauri::command]
pub async fn list_market_skills(
    app: AppHandle,
    state: State<'_, AppState>,
    refresh: bool,
) -> CcResult<cc_core::skill_market::MarketPayload> {
    let cache_path = state.data_dir.join("skill-market.json");
    let bundled = bundled_market_path(&app);
    tauri::async_runtime::spawn_blocking(move || {
        if refresh {
            return match cc_core::skill_market::refresh_market(&cache_path) {
                Ok(_) => Ok(cc_core::skill_market::load_market(
                    bundled.as_deref(),
                    &cache_path,
                )),
                Err(error) => {
                    let mut local =
                        cc_core::skill_market::load_market(bundled.as_deref(), &cache_path);
                    if local.items.is_empty() {
                        return Err(error);
                    }
                    local.warnings.push(error.message);
                    Ok(local)
                }
            };
        }
        let local = cc_core::skill_market::load_market(bundled.as_deref(), &cache_path);
        if !local.items.is_empty() {
            return Ok(local);
        }
        cc_core::skill_market::refresh_market(&cache_path)
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("丹方市场任务失败: {error}")))?
}

fn bundled_market_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(dir) = app.path().resource_dir() {
        dirs.push(dir.join("market"));
        dirs.push(dir.join("resources").join("market"));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        dirs.push(parent.join("market"));
        dirs.push(parent.join("resources").join("market"));
    }
    dirs.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("market"),
    );
    dirs.into_iter()
        .map(|dir| dir.join("skills-index.json"))
        .find(|path| path.is_file())
}

#[tauri::command]
pub async fn search_market_skills(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
    refresh: bool,
) -> CcResult<cc_core::skill_market::MarketPayload> {
    let cache_dir = state.data_dir.as_ref().clone();
    let bundled = bundled_market_path(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let query = query.trim().to_string();
        if query.is_empty() {
            return Err(CcError::validation("请输入要搜索的技能关键词"));
        }
        if query.chars().count() > 96 {
            return Err(CcError::validation("搜索关键词不能超过 96 个字符"));
        }

        let cache_path = cache_dir.join("skill-market.json");
        let local = cc_core::skill_market::load_market(bundled.as_deref(), &cache_path);
        if !refresh && !local.items.is_empty() {
            return Ok(cc_core::skill_market::filter_market(&local, &query));
        }

        match cc_core::skill_market::search_market(&query, &cache_dir, refresh) {
            Ok(payload) if !payload.items.is_empty() || local.items.is_empty() => Ok(payload),
            Ok(_) => Ok(cc_core::skill_market::filter_market(&local, &query)),
            Err(error) if !local.items.is_empty() => {
                let mut filtered = cc_core::skill_market::filter_market(&local, &query);
                filtered.warnings.push(error.message);
                Ok(filtered)
            }
            Err(error) => Err(error),
        }
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("丹方市场搜索失败: {error}")))?
}

#[tauri::command]
pub async fn open_external_url(url: String) -> CcResult<()> {
    let parsed = url::Url::parse(url.trim())
        .map_err(|_| CcError::validation("链接格式无效"))?;
    if parsed.scheme() != "https" || parsed.host_str() != Some("github.com") {
        return Err(CcError::validation("只允许打开 GitHub 链接"));
    }
    let target = parsed.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        let mut command = {
            let mut command = Command::new("rundll32");
            command.args(["url.dll,FileProtocolHandler", &target]);
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
            command
        };
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut command = Command::new("open");
            command.arg(&target);
            command
        };
        #[cfg(all(unix, not(target_os = "macos")))]
        let mut command = {
            let mut command = Command::new("xdg-open");
            command.arg(&target);
            command
        };
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| CcError::io("无法打开浏览器", error))?;
        Ok(())
    })
    .await
    .map_err(|error| CcError::new("TASK_FAILED", format!("打开链接任务失败: {error}")))?
}

#[tauri::command]
pub async fn add_skill_triggers(
    state: State<'_, AppState>,
    skill_id: String,
    triggers: Vec<String>,
) -> CcResult<SkillRecord> {
    let db = state.database()?;
    let mut record = db
        .list_skills()?
        .into_iter()
        .find(|skill| skill.id == skill_id)
        .ok_or_else(|| CcError::not_found("未找到丹方"))?;
    if record.builtin {
        return Err(CcError::validation("内置丹方无需绑定触发词"));
    }
    let mut changed = false;
    for trigger in triggers {
        let cleaned: String = trigger
            .trim()
            .chars()
            .filter(|ch| !ch.is_control())
            .take(24)
            .collect();
        if cleaned.chars().count() < 2 || record.triggers.len() >= 24 {
            continue;
        }
        if !record
            .triggers
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&cleaned))
        {
            record.triggers.push(cleaned);
            changed = true;
        }
    }
    if changed {
        record.content_hash = cc_core::skills::hash_skill(&record.id, &record.instruction);
        db.upsert_skill(&record)?;
    }
    Ok(record)
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let prefix = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn empty_test_state() -> (tempfile::TempDir, AppState) {
        let directory = tempfile::tempdir().expect("temp directory");
        let data_dir = directory.path().join("app-data");
        let database_path = data_dir.join("codecauldron.sqlite3");
        assert!(!database_path.exists(), "test must start with an empty database");
        let database = cc_core::store::Database::open(&database_path).expect("open empty database");
        (directory, AppState::new(database, data_dir))
    }

    #[test]
    fn orb_prompt_is_trimmed_and_accepts_all_valid_heat_levels() {
        for heat in ["quick", "standard", "deep"] {
            let request = validate_orb_prompt("  把登录页做得更清爽  ", heat).expect("valid orb prompt");
            assert_eq!(request, "把登录页做得更清爽");
        }
    }

    #[test]
    fn orb_prompt_rejects_empty_oversized_and_unknown_heat_input() {
        assert!(validate_orb_prompt("   ", "standard").is_err());
        let oversized = "炉".repeat(ORB_REQUEST_LIMIT_CHARS + 1);
        assert!(validate_orb_prompt(&oversized, "standard").is_err());
        assert!(validate_orb_prompt("修复接口", "turbo").is_err());
    }

    #[test]
    fn export_replaces_existing_file_and_preserves_content() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("history.json");
        fs::write(&path, b"old").expect("seed file");

        write_export_atomically(&path, b"new export").expect("atomic export");

        assert_eq!(fs::read(&path).expect("read export"), b"new export");
    }

    #[test]
    fn cancel_flag_stops_the_direct_child_process() {
        #[cfg(target_os = "windows")]
        let mut command = {
            let mut command = Command::new("ping.exe");
            command.args(["-n", "10", "127.0.0.1"]);
            command
        };
        #[cfg(not(target_os = "windows"))]
        let mut command = {
            let mut command = Command::new("sleep");
            command.arg("10");
            command
        };
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn long-running child");
        let cancel = Arc::new(AtomicBool::new(false));
        let trigger = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            trigger.store(true, Ordering::SeqCst);
        });

        let started = Instant::now();
        let (_, cancelled) = wait_for_child(&mut child, &cancel).expect("wait for child");

        assert!(cancelled);
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn expired_github_deadline_prevents_skill_persistence() {
        let (_directory, state) = empty_test_state();
        let record = SkillRecord {
            id: "github-expired-test".into(),
            name: "Expired fixture".into(),
            description: "Must not be persisted".into(),
            triggers: vec!["expired".into()],
            scenarios: vec![],
            instruction: "Fixture".into(),
            source: "https://github.com/owner/repo".into(),
            source_revision: Some("0123456789abcdef0123456789abcdef01234567".into()),
            license: "MIT".into(),
            version: "1.0.0".into(),
            enabled: true,
            priority: 150,
            builtin: false,
            content_hash: "expired-fixture-hash".into(),
        };
        let error = persist_imported_skill_until(
            &state,
            record,
            Some(tokio::time::Instant::now()),
        )
        .expect_err("expired deadline must prevent persistence");
        assert_eq!(error.code, "SKILL_IMPORT_TIMEOUT");
        let skills = state
            .database()
            .expect("database")
            .list_skills()
            .expect("skills");
        assert!(!skills.iter().any(|skill| skill.id == "github-expired-test"));
    }

    #[test]
    fn github_import_lease_is_global_per_repo_until_released() {
        let (_directory, state) = empty_test_state();
        let first = state
            .try_acquire_skill_import("owner/repo")
            .expect("first lease");
        let duplicate = state
            .try_acquire_skill_import("owner/repo")
            .expect_err("same repo must be rejected while active");
        assert_eq!(duplicate.code, "SKILL_IMPORT_IN_PROGRESS");
        assert!(duplicate.recovery.as_deref().is_some_and(|text| text.contains("当前导入")));

        let other = state
            .try_acquire_skill_import("owner/other")
            .expect("different repo remains independent");
        drop(first);
        let retry = state
            .try_acquire_skill_import("owner/repo")
            .expect("lease releases after drop");
        drop((other, retry));
    }
}
