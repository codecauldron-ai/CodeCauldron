use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use cc_core::store::Database;
use cc_core::{CcError, CcResult, ProviderConfig};

use crate::dto::AppSettings;
use crate::platform::TargetIdentity;
use crate::vault::SecretVault;

pub const SETTINGS_KEY: &str = "app_settings";
pub const ACTIVE_PROJECT_KEY: &str = "active_project_id";

#[derive(Debug, Clone)]
pub struct PendingAgent {
    pub executable: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub prompt: String,
    pub digest: String,
    pub created_at_ms: u64,
}

#[derive(Debug)]
pub struct SkillImportLease {
    active: Arc<Mutex<HashSet<String>>>,
    key: String,
}

impl Drop for SkillImportLease {
    fn drop(&mut self) {
        if let Ok(mut active) = self.active.lock() {
            active.remove(&self.key);
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<Database>>,
    pub vault: Arc<SecretVault>,
    pub data_dir: Arc<PathBuf>,
    pub target: Arc<Mutex<Option<TargetIdentity>>>,
    pub pending_agents: Arc<Mutex<HashMap<String, PendingAgent>>>,
    pub running_agents: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    pub active_skill_imports: Arc<Mutex<HashSet<String>>>,
    pub registered_shortcut: Arc<Mutex<Option<String>>>,
    pub startup_warnings: Arc<Mutex<Vec<String>>>,
}

impl AppState {
    pub fn new(database: Database, data_dir: PathBuf) -> Self {
        Self {
            db: Arc::new(Mutex::new(database)),
            vault: Arc::new(SecretVault),
            data_dir: Arc::new(data_dir),
            target: Arc::new(Mutex::new(None)),
            pending_agents: Arc::new(Mutex::new(HashMap::new())),
            running_agents: Arc::new(Mutex::new(HashMap::new())),
            active_skill_imports: Arc::new(Mutex::new(HashSet::new())),
            registered_shortcut: Arc::new(Mutex::new(None)),
            startup_warnings: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn database(&self) -> CcResult<MutexGuard<'_, Database>> {
        self.db
            .lock()
            .map_err(|_| CcError::new("STATE_LOCKED", "本地数据库暂时不可用，请重试").retryable())
    }

    pub fn try_acquire_skill_import(&self, key: &str) -> CcResult<SkillImportLease> {
        if key.trim().is_empty() {
            return Err(CcError::new("SKILL_IMPORT_LOCK_INVALID", "丹方导入锁键不能为空"));
        }
        let mut active = self
            .active_skill_imports
            .lock()
            .map_err(|_| CcError::new("STATE_LOCKED", "丹方导入锁暂时不可用，请重试").retryable())?;
        if !active.insert(key.to_string()) {
            return Err(CcError::new(
                "SKILL_IMPORT_IN_PROGRESS",
                "该 GitHub 仓库的丹方正在导入，请等待当前导入完成",
            )
            .retryable()
            .with_recovery("无需重复点击；当前导入结束后即可重试。"));
        }
        Ok(SkillImportLease {
            active: self.active_skill_imports.clone(),
            key: key.to_string(),
        })
    }

    pub fn target_identity(&self) -> CcResult<Option<TargetIdentity>> {
        self.target
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| CcError::new("STATE_LOCKED", "目标窗口状态暂时不可用，请重试").retryable())
    }
}

pub fn load_settings(db: &Database) -> CcResult<AppSettings> {
    match db.get_setting(SETTINGS_KEY)? {
        Some(raw) => serde_json::from_str(&raw)
            .map_err(|_| CcError::new("CORRUPT_SETTINGS", "本地设置无法解析，请恢复默认设置")),
        None => Ok(AppSettings::default()),
    }
}

pub fn validate_settings(settings: &AppSettings) -> CcResult<()> {
    if !matches!(settings.locale.as_str(), "zh-CN" | "en-US") {
        return Err(CcError::validation("界面语言仅支持 zh-CN 或 en-US"));
    }
    if !(1..=100).contains(&settings.top_k) {
        return Err(CcError::validation("Top-K 必须介于 1 和 100"));
    }
    let values = [
        ("唤起", &settings.shortcuts.summon),
        ("一转", &settings.shortcuts.quick),
        ("三转", &settings.shortcuts.standard),
        ("九转", &settings.shortcuts.deep),
        ("复制", &settings.shortcuts.copy),
        ("注入", &settings.shortcuts.inject),
        ("关闭", &settings.shortcuts.close),
    ];
    for (label, value) in values {
        if value.trim().is_empty() || value.chars().count() > 64 {
            return Err(CcError::validation(format!("{label}快捷键不能为空且不能超过 64 个字符")));
        }
    }
    for left in 0..values.len() {
        for right in (left + 1)..values.len() {
            if values[left].1.eq_ignore_ascii_case(values[right].1) {
                return Err(CcError::validation(format!(
                    "快捷键冲突：{} 与 {} 不能相同",
                    values[left].0, values[right].0
                )));
            }
        }
    }
    if let Some(command) = settings.agent_command.as_deref() {
        if command.chars().count() > 2_000 {
            return Err(CcError::validation("Agent 启动命令不能超过 2000 个字符"));
        }
    }
    Ok(())
}

pub fn save_settings(db: &Database, settings: &AppSettings) -> CcResult<()> {
    validate_settings(settings)?;
    let value = serde_json::to_string(settings)
        .map_err(|error| CcError::new("SETTINGS_SERIALIZE", format!("无法序列化设置: {error}")))?;
    db.set_setting(SETTINGS_KEY, &value)
}

pub fn active_project_id(db: &Database) -> CcResult<Option<String>> {
    db.get_setting(ACTIVE_PROJECT_KEY)
}

pub fn set_active_project_id(db: &Database, project_id: &str) -> CcResult<()> {
    db.set_setting(ACTIVE_PROJECT_KEY, project_id)
}

pub fn providers_with_key_status(
    db: &Database,
    vault: &SecretVault,
) -> CcResult<Vec<ProviderConfig>> {
    let mut providers = db.list_providers()?;
    for provider in &mut providers {
        provider.has_key = provider
            .keyring_account
            .as_deref()
            .map(|account| vault.has(account))
            .unwrap_or(false);
    }
    Ok(providers)
}

pub fn provider_with_key_status(
    provider: &mut ProviderConfig,
    vault: &SecretVault,
) {
    provider.has_key = provider
        .keyring_account
        .as_deref()
        .map(|account| vault.has(account))
        .unwrap_or(false);
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

pub fn lock_error() -> CcError {
    CcError::new("STATE_LOCKED", "应用状态暂时不可用，请重试").retryable()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_valid() {
        assert!(validate_settings(&AppSettings::default()).is_ok());
    }

    #[test]
    fn rejects_duplicate_shortcuts_and_out_of_range_top_k() {
        let mut settings = AppSettings::default();
        settings.shortcuts.copy = settings.shortcuts.summon.clone();
        assert!(validate_settings(&settings).is_err());

        let mut settings = AppSettings::default();
        settings.top_k = 101;
        assert!(validate_settings(&settings).is_err());
    }
}
