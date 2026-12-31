use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{SecondsFormat, Utc};
use rusqlite::types::Value;
use rusqlite::{
    params, params_from_iter, Connection, OpenFlags, OptionalExtension, TransactionBehavior,
};
use sha2::{Digest, Sha256};

use crate::error::{CcError, CcResult};
use crate::models::{
    Citation, ContextSnapshot, GenerationRecord, HistoryFilter, IndexedFile,
    ProjectContextCard, ProjectSummary, PromptSectionValue, ProviderConfig, RedactionNotice,
    SaveGenerationInput, SectionKey, SkillRecord, SymbolRef, UsageBucket,
};
use crate::scanner::{ScanOutput, scan_project};
use crate::skills::{builtin_skills, hash_skill};

#[derive(Debug, Clone)]
pub struct ProjectRefreshStart {
    pub project_path: String,
    pub scan_id: String,
    pub generation: i64,
}

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATION_1: &str = r#"
CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    canonical_path TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    index_generation INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    last_opened_at TEXT NOT NULL
);

CREATE TABLE scan_runs (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK (status IN ('running', 'committed', 'abandoned')),
    base_generation INTEGER NOT NULL,
    committed_generation INTEGER,
    seen_count INTEGER NOT NULL DEFAULT 0,
    changed_count INTEGER NOT NULL DEFAULT 0,
    deleted_count INTEGER NOT NULL DEFAULT 0,
    started_at TEXT NOT NULL,
    completed_at TEXT,
    interrupted_at TEXT
);
CREATE UNIQUE INDEX idx_scan_runs_one_running
    ON scan_runs(project_id) WHERE status = 'running';

CREATE TABLE scan_staging (
    scan_id TEXT NOT NULL REFERENCES scan_runs(id) ON DELETE CASCADE,
    relative_path TEXT NOT NULL,
    change_kind TEXT NOT NULL CHECK (change_kind IN ('upsert', 'delete')),
    payload_json TEXT,
    PRIMARY KEY (scan_id, relative_path)
);

CREATE TABLE context_versions (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    scan_id TEXT NOT NULL UNIQUE REFERENCES scan_runs(id) ON DELETE RESTRICT,
    index_generation INTEGER NOT NULL,
    card_json TEXT NOT NULL,
    redactions_json TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL
);
CREATE INDEX idx_context_versions_project ON context_versions(project_id, created_at DESC);

CREATE TABLE file_index (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    relative_path TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    language TEXT NOT NULL,
    protected_kind TEXT,
    safe_excerpt TEXT NOT NULL,
    indexed_at TEXT NOT NULL,
    UNIQUE (project_id, relative_path)
);
CREATE INDEX idx_file_index_project ON file_index(project_id);

CREATE TABLE symbols (
    id TEXT PRIMARY KEY,
    file_id TEXT NOT NULL REFERENCES file_index(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    signature TEXT NOT NULL DEFAULT '',
    line INTEGER NOT NULL,
    UNIQUE (file_id, name, line, kind)
);
CREATE INDEX idx_symbols_name ON symbols(name);

CREATE TABLE models (
    id TEXT PRIMARY KEY,
    provider_kind TEXT NOT NULL,
    preset TEXT,
    display_name TEXT NOT NULL,
    base_url TEXT NOT NULL,
    model_name TEXT NOT NULL,
    keyring_account TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    priority INTEGER NOT NULL DEFAULT 100,
    timeout_ms INTEGER NOT NULL DEFAULT 30000,
    max_retries INTEGER NOT NULL DEFAULT 2,
    input_cost_per_million REAL,
    output_cost_per_million REAL,
    currency TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE generations (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    model_id TEXT REFERENCES models(id) ON DELETE SET NULL,
    model_label TEXT,
    original_request TEXT NOT NULL,
    context_version_id TEXT REFERENCES context_versions(id) ON DELETE SET NULL,
    prompt_text TEXT NOT NULL,
    heat TEXT NOT NULL,
    status TEXT NOT NULL,
    usage_kind TEXT NOT NULL DEFAULT 'offline',
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    latency_ms INTEGER NOT NULL DEFAULT 0,
    estimated_cost REAL,
    created_at TEXT NOT NULL,
    favorite INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_generations_project_created ON generations(project_id, created_at DESC);
CREATE INDEX idx_generations_favorite ON generations(favorite, created_at DESC);

CREATE TABLE prompt_sections (
    id TEXT PRIMARY KEY,
    generation_id TEXT NOT NULL REFERENCES generations(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    key TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    locked INTEGER NOT NULL DEFAULT 0,
    UNIQUE (generation_id, position)
);

CREATE TABLE generation_citations (
    id TEXT PRIMARY KEY,
    generation_id TEXT NOT NULL REFERENCES generations(id) ON DELETE CASCADE,
    scan_id TEXT,
    relative_path TEXT NOT NULL,
    start_line INTEGER NOT NULL,
    end_line INTEGER NOT NULL,
    symbol TEXT,
    excerpt_redacted TEXT NOT NULL DEFAULT '',
    excerpt_sha256 TEXT NOT NULL DEFAULT '',
    score REAL NOT NULL
);

CREATE TABLE usage_events (
    id TEXT PRIMARY KEY,
    model_id TEXT REFERENCES models(id) ON DELETE SET NULL,
    generation_id TEXT REFERENCES generations(id) ON DELETE SET NULL,
    usage_kind TEXT NOT NULL DEFAULT 'model',
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    estimated_cost REAL,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    success INTEGER NOT NULL DEFAULT 1,
    error_code TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_usage_events_created ON usage_events(created_at DESC);

CREATE TABLE skills (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    triggers_json TEXT NOT NULL,
    scenarios_json TEXT NOT NULL,
    instruction TEXT NOT NULL,
    source TEXT NOT NULL,
    source_revision TEXT,
    license TEXT NOT NULL,
    version TEXT NOT NULL,
    folder_path TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    priority INTEGER NOT NULL DEFAULT 100,
    builtin INTEGER NOT NULL DEFAULT 0,
    imported_at TEXT NOT NULL,
    content_hash TEXT NOT NULL
);
CREATE INDEX idx_skills_hash ON skills(content_hash);

CREATE TABLE generation_skills (
    generation_id TEXT NOT NULL REFERENCES generations(id) ON DELETE CASCADE,
    skill_id TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    manual INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (generation_id, skill_id)
);

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
"#;

const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "initial_local_schema",
    sql: MIGRATION_1,
}];

pub struct Database {
    path: PathBuf,
    conn: Connection,
    backup_enabled: bool,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> CcResult<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| CcError::io("无法创建应用数据目录", error))?;
        }
        let conn = Connection::open(&path)
            .map_err(|error| CcError::storage("无法打开本地数据库", error))?;
        let mut database = Self {
            path,
            conn,
            backup_enabled: true,
        };
        database.configure()?;
        database.migrate()?;
        database.seed_builtin_skills()?;
        Ok(database)
    }

    pub fn open_in_memory() -> CcResult<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|error| CcError::storage("无法打开内存数据库", error))?;
        let mut database = Self {
            path: PathBuf::from(":memory:"),
            conn,
            backup_enabled: false,
        };
        database.configure()?;
        database.migrate()?;
        database.seed_builtin_skills()?;
        Ok(database)
    }

    pub fn open_read_only(path: impl AsRef<Path>) -> CcResult<Self> {
        let path = path.as_ref().to_path_buf();
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|error| CcError::storage("无法以只读方式打开本地数据库", error))?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA query_only = ON;",
        )
        .map_err(|error| CcError::storage("无法配置只读数据库连接", error))?;
        Ok(Self {
            path,
            conn,
            backup_enabled: false,
        })
    }

    pub fn database_path(&self) -> &Path {
        &self.path
    }

    fn configure(&self) -> CcResult<()> {
        self.conn
            .execute_batch(
                "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA journal_mode = WAL;",
            )
            .map_err(|error| CcError::storage("无法配置本地数据库", error))
    }

    fn migrate(&mut self) -> CcResult<()> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                    version INTEGER PRIMARY KEY,
                    name TEXT NOT NULL,
                    checksum TEXT NOT NULL,
                    applied_at TEXT NOT NULL
                );",
            )
            .map_err(|error| CcError::storage("无法初始化迁移表", error))?;

        let applied = {
            let mut statement = self
                .conn
                .prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")
                .map_err(|error| CcError::storage("无法读取迁移记录", error))?;
            statement
                .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
                .map_err(|error| CcError::storage("无法读取迁移记录", error))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| CcError::storage("无法读取迁移记录", error))?
        };

        for migration in MIGRATIONS {
            if let Some((_, checksum)) = applied.iter().find(|(version, _)| *version == migration.version)
                && checksum != &sha256(migration.sql.as_bytes())
            {
                return Err(CcError::new(
                    "MIGRATION_CHECKSUM_MISMATCH",
                    format!("迁移 {} 的校验和与记录不一致", migration.name),
                ));
            }
        }

        for migration in MIGRATIONS {
            if applied.iter().any(|(version, _)| *version == migration.version) {
                continue;
            }
            if self.backup_enabled {
                let table_count: i64 = self
                    .conn
                    .query_row(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(|error| CcError::storage("无法检查数据库状态", error))?;
                if table_count > 1 {
                    self.backup_before_migration(migration.version)?;
                }
            }

            let transaction = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| CcError::storage("无法开始迁移事务", error))?;
            transaction
                .execute_batch(migration.sql)
                .map_err(|error| CcError::storage("迁移失败，原版本保持不变", error))?;
            transaction
                .execute(
                    "INSERT INTO schema_migrations(version, name, checksum, applied_at) VALUES (?1, ?2, ?3, ?4)",
                    params![
                        migration.version,
                        migration.name,
                        sha256(migration.sql.as_bytes()),
                        now()
                    ],
                )
                .map_err(|error| CcError::storage("无法记录迁移版本", error))?;
            transaction
                .pragma_update(None, "user_version", migration.version)
                .map_err(|error| CcError::storage("无法更新数据库版本", error))?;
            transaction
                .commit()
                .map_err(|error| CcError::storage("无法提交迁移", error))?;
        }
        Ok(())
    }

    fn backup_before_migration(&self, version: i64) -> CcResult<()> {
        let Some(parent) = self.path.parent() else {
            return Ok(());
        };
        let backup_dir = parent.join("backups");
        fs::create_dir_all(&backup_dir)
            .map_err(|error| CcError::io("无法创建迁移备份目录", error))?;
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or_default();
        let backup_path = backup_dir.join(format!("pre-migration-v{version}-{nonce}.db"));
        self.conn
            .execute("VACUUM INTO ?1", params![backup_path.to_string_lossy().to_string()])
            .map_err(|error| CcError::storage("迁移前备份失败，数据库未改动", error))?;
        Ok(())
    }

    fn seed_builtin_skills(&self) -> CcResult<()> {
        for skill in builtin_skills() {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO skills(
                        id, name, description, triggers_json, scenarios_json, instruction,
                        source, source_revision, license, version, enabled, priority, builtin,
                        imported_at, content_hash
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, ?13, ?14)",
                    params![
                        skill.id,
                        skill.name,
                        skill.description,
                        serde_json::to_string(&skill.triggers).unwrap_or_else(|_| "[]".into()),
                        serde_json::to_string(&skill.scenarios).unwrap_or_else(|_| "[]".into()),
                        skill.instruction,
                        skill.source,
                        skill.source_revision,
                        skill.license,
                        skill.version,
                        skill.enabled as i64,
                        skill.priority,
                        now(),
                        skill.content_hash
                    ],
                )
                .map_err(|error| CcError::storage("无法初始化内置丹方", error))?;
        }
        Ok(())
    }

    pub fn recover_abandoned_scans(&mut self) -> CcResult<usize> {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始扫描恢复事务", error))?;
        let running = {
            let mut statement = transaction
                .prepare("SELECT id FROM scan_runs WHERE status = 'running'")
                .map_err(|error| CcError::storage("无法读取未完成扫描", error))?;
            statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|error| CcError::storage("无法读取未完成扫描", error))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| CcError::storage("无法读取未完成扫描", error))?
        };
        for scan_id in &running {
            transaction
                .execute("DELETE FROM scan_staging WHERE scan_id = ?1", params![scan_id])
                .map_err(|error| CcError::storage("无法清理中断扫描暂存", error))?;
            transaction
                .execute(
                    "UPDATE scan_runs SET status = 'abandoned', interrupted_at = ?2 WHERE id = ?1",
                    params![scan_id, now()],
                )
                .map_err(|error| CcError::storage("无法标记中断扫描", error))?;
        }
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交扫描恢复", error))?;
        Ok(running.len())
    }

    pub fn register_project(&mut self, canonical_path: &str, name: &str) -> CcResult<ProjectSummary> {
        if canonical_path.trim().is_empty() {
            return Err(CcError::validation("项目路径不能为空"));
        }
        let derived = Path::new(canonical_path)
            .file_name()
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .unwrap_or("project");
        let display_name = if name.trim().is_empty() { derived } else { name.trim() };
        let timestamp = now();
        self.conn
            .execute(
                "INSERT INTO projects(id, canonical_path, display_name, pinned, index_generation, created_at, last_opened_at)
                 VALUES (?1, ?2, ?3, 0, 0, ?4, ?4)
                 ON CONFLICT(canonical_path) DO UPDATE SET
                    display_name = excluded.display_name,
                    last_opened_at = excluded.last_opened_at",
                params![uuid::Uuid::new_v4().to_string(), canonical_path, display_name, timestamp],
            )
            .map_err(|error| CcError::storage("无法保存项目", error))?;
        self.get_project_by_path(canonical_path)?
            .ok_or_else(|| CcError::not_found("项目保存后无法读取"))
    }

    pub fn list_recent_projects(&self, limit: usize) -> CcResult<Vec<ProjectSummary>> {
        let limit = limit.clamp(1, 10) as i64;
        let mut statement = self
            .conn
            .prepare(
                "SELECT id, display_name, canonical_path, pinned, last_opened_at, index_generation
                 FROM projects ORDER BY pinned DESC, last_opened_at DESC LIMIT ?1",
            )
            .map_err(|error| CcError::storage("无法读取最近项目", error))?;
        let rows = statement
            .query_map(params![limit], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)? != 0,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })
            .map_err(|error| CcError::storage("无法读取最近项目", error))?;
        let mut projects = Vec::new();
        for row in rows {
            let (id, name, path, pinned, last_opened_at, index_generation) =
                row.map_err(|error| CcError::storage("无法读取最近项目", error))?;
            projects.push(ProjectSummary {
                id,
                name,
                exists: Path::new(&path).is_dir(),
                canonical_path: path,
                pinned,
                last_opened_at,
                index_generation,
            });
        }
        Ok(projects)
    }

    pub fn get_project(&self, id: &str) -> CcResult<ProjectSummary> {
        self.query_project("id = ?1", id)?
            .ok_or_else(|| CcError::not_found("未找到项目"))
    }

    pub fn get_project_by_path(&self, path: &str) -> CcResult<Option<ProjectSummary>> {
        self.query_project("canonical_path = ?1", path)
    }

    fn query_project(&self, condition: &str, value: &str) -> CcResult<Option<ProjectSummary>> {
        let sql = format!(
            "SELECT id, display_name, canonical_path, pinned, last_opened_at, index_generation FROM projects WHERE {condition}"
        );
        let row = self
            .conn
            .query_row(&sql, params![value], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)? != 0,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })
            .optional()
            .map_err(|error| CcError::storage("无法读取项目", error))?;
        Ok(row.map(|(id, name, path, pinned, last_opened_at, index_generation)| ProjectSummary {
            id,
            name,
            exists: Path::new(&path).is_dir(),
            canonical_path: path,
            pinned,
            last_opened_at,
            index_generation,
        }))
    }

    pub fn touch_project(&self, id: &str) -> CcResult<()> {
        let changed = self
            .conn
            .execute(
                "UPDATE projects SET last_opened_at = ?2 WHERE id = ?1",
                params![id, now()],
            )
            .map_err(|error| CcError::storage("无法更新项目时间", error))?;
        if changed == 0 {
            return Err(CcError::not_found("未找到项目"));
        }
        Ok(())
    }

    pub fn set_project_pinned(&self, id: &str, pinned: bool) -> CcResult<()> {
        let changed = self
            .conn
            .execute(
                "UPDATE projects SET pinned = ?2 WHERE id = ?1",
                params![id, pinned as i64],
            )
            .map_err(|error| CcError::storage("无法更新置顶状态", error))?;
        if changed == 0 {
            return Err(CcError::not_found("未找到项目"));
        }
        Ok(())
    }

    pub fn remove_project(&mut self, project_id: &str) -> CcResult<()> {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始删除项目事务", error))?;
        let exists: Option<i64> = transaction
            .query_row(
                "SELECT 1 FROM projects WHERE id = ?1",
                params![project_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| CcError::storage("无法读取项目", error))?;
        if exists.is_none() {
            return Err(CcError::not_found("未找到项目"));
        }
        for sql in [
            "DELETE FROM usage_events WHERE generation_id IN (SELECT id FROM generations WHERE project_id = ?1)",
            "DELETE FROM generation_skills WHERE generation_id IN (SELECT id FROM generations WHERE project_id = ?1)",
            "DELETE FROM generation_citations WHERE generation_id IN (SELECT id FROM generations WHERE project_id = ?1)",
            "DELETE FROM prompt_sections WHERE generation_id IN (SELECT id FROM generations WHERE project_id = ?1)",
            "DELETE FROM symbols WHERE file_id IN (SELECT id FROM file_index WHERE project_id = ?1)",
            "DELETE FROM file_index WHERE project_id = ?1",
            "DELETE FROM context_versions WHERE project_id = ?1",
            "DELETE FROM scan_staging WHERE scan_id IN (SELECT id FROM scan_runs WHERE project_id = ?1)",
            "DELETE FROM scan_runs WHERE project_id = ?1",
            "DELETE FROM generations WHERE project_id = ?1",
            "DELETE FROM projects WHERE id = ?1",
        ] {
            transaction
                .execute(sql, params![project_id])
                .map_err(|error| CcError::storage("无法删除项目数据", error))?;
        }
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交项目删除", error))
    }

    pub fn start_project_refresh(&mut self, project_id: &str) -> CcResult<ProjectRefreshStart> {
        let project = self.get_project(project_id)?;
        let scan_id = self.begin_scan(project_id, project.index_generation)?;
        Ok(ProjectRefreshStart {
            project_path: project.canonical_path,
            scan_id,
            generation: project.index_generation + 1,
        })
    }

    pub fn abandon_project_refresh(&mut self, scan_id: &str) -> CcResult<()> {
        self.abandon_scan(scan_id)
    }

    pub fn finish_project_refresh(
        &mut self,
        project_id: &str,
        scan_id: &str,
        mut scan: ScanOutput,
    ) -> CcResult<ContextSnapshot> {
        if let Err(error) = self.stage_scan(
            project_id,
            scan_id,
            &scan.files,
            &scan.seen_paths,
            scan.card.scan_stats.truncated,
        ) {
            let _ = self.abandon_scan(scan_id);
            return Err(error);
        }
        let truncated = scan.card.scan_stats.truncated;
        let context_version_id = match self.commit_scan(
            project_id,
            scan_id,
            &mut scan.card,
            &scan.redactions,
            &scan.seen_paths,
            truncated,
        ) {
            Ok(id) => id,
            Err(error) => {
                let _ = self.abandon_scan(scan_id);
                return Err(error);
            }
        };
        Ok(ContextSnapshot {
            context_version_id,
            card: scan.card,
            redactions: scan.redactions,
        })
    }

    pub fn refresh_project(&mut self, project_id: &str) -> CcResult<ContextSnapshot> {
        let start = self.start_project_refresh(project_id)?;
        let scan = match scan_project(
            Path::new(&start.project_path),
            &start.scan_id,
            start.generation,
        ) {
            Ok(scan) => scan,
            Err(error) => {
                let _ = self.abandon_scan(&start.scan_id);
                return Err(error);
            }
        };
        self.finish_project_refresh(project_id, &start.scan_id, scan)
    }

    fn begin_scan(&self, project_id: &str, base_generation: i64) -> CcResult<String> {
        let scan_id = uuid::Uuid::new_v4().to_string();
        self.conn
            .execute(
                "INSERT INTO scan_runs(id, project_id, status, base_generation, started_at)
                 VALUES (?1, ?2, 'running', ?3, ?4)",
                params![scan_id, project_id, base_generation, now()],
            )
            .map_err(|error| {
                if error.to_string().contains("UNIQUE") {
                    CcError::new("SCAN_ALREADY_RUNNING", "该项目已有扫描正在进行")
                } else {
                    CcError::storage("无法开始扫描", error)
                }
            })?;
        Ok(scan_id)
    }

    fn abandon_scan(&mut self, scan_id: &str) -> CcResult<()> {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法清理失败扫描", error))?;
        transaction
            .execute("DELETE FROM scan_staging WHERE scan_id = ?1", params![scan_id])
            .map_err(|error| CcError::storage("无法清理失败扫描", error))?;
        transaction
            .execute(
                "UPDATE scan_runs SET status = 'abandoned', interrupted_at = ?2 WHERE id = ?1 AND status = 'running'",
                params![scan_id, now()],
            )
            .map_err(|error| CcError::storage("无法标记失败扫描", error))?;
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交失败扫描清理", error))
    }

    fn stage_scan(
        &mut self,
        project_id: &str,
        scan_id: &str,
        files: &[IndexedFile],
        seen_paths: &[String],
        truncated: bool,
    ) -> CcResult<()> {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始扫描暂存事务", error))?;
        transaction
            .execute("DELETE FROM scan_staging WHERE scan_id = ?1", params![scan_id])
            .map_err(|error| CcError::storage("无法清理扫描暂存", error))?;
        for file in files {
            let payload = serde_json::to_string(file)
                .map_err(|error| CcError::new("SERIALIZE_ERROR", format!("无法序列化索引: {error}")))?;
            transaction
                .execute(
                    "INSERT INTO scan_staging(scan_id, relative_path, change_kind, payload_json)
                     VALUES (?1, ?2, 'upsert', ?3)",
                    params![scan_id, file.relative_path, payload],
                )
                .map_err(|error| CcError::storage("无法写入扫描暂存", error))?;
        }
        if !truncated {
            let current = seen_paths.iter().cloned().collect::<HashSet<_>>();
            let previous = {
                let mut statement = transaction
                    .prepare("SELECT relative_path FROM file_index WHERE project_id = ?1")
                    .map_err(|error| CcError::storage("无法读取旧索引路径", error))?;
                statement
                    .query_map(params![project_id], |row| row.get::<_, String>(0))
                    .map_err(|error| CcError::storage("无法读取旧索引路径", error))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| CcError::storage("无法读取旧索引路径", error))?
            };
            for path in previous {
                if !current.contains(&path) {
                    transaction
                        .execute(
                            "INSERT INTO scan_staging(scan_id, relative_path, change_kind, payload_json)
                             VALUES (?1, ?2, 'delete', NULL)",
                            params![scan_id, path],
                        )
                        .map_err(|error| CcError::storage("无法写入删除暂存", error))?;
                }
            }
        }
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交扫描暂存", error))
    }

    fn commit_scan(
        &mut self,
        project_id: &str,
        scan_id: &str,
        card: &mut ProjectContextCard,
        redactions: &[RedactionNotice],
        seen_paths: &[String],
        truncated: bool,
    ) -> CcResult<String> {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始扫描提交事务", error))?;
        let run: Option<(String, i64)> = transaction
            .query_row(
                "SELECT status, index_generation FROM scan_runs JOIN projects ON projects.id = scan_runs.project_id
                 WHERE scan_runs.id = ?1 AND scan_runs.project_id = ?2",
                params![scan_id, project_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|error| CcError::storage("无法读取扫描状态", error))?;
        let Some((status, current_generation)) = run else {
            return Err(CcError::not_found("扫描记录不存在"));
        };
        if status != "running" {
            return Err(CcError::new("SCAN_NOT_RUNNING", "扫描记录不在运行状态"));
        }
        let generation = current_generation + 1;
        let staging = {
            let mut statement = transaction
                .prepare(
                    "SELECT relative_path, change_kind, payload_json FROM scan_staging WHERE scan_id = ?1",
                )
                .map_err(|error| CcError::storage("无法读取扫描暂存", error))?;
            statement
                .query_map(params![scan_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                })
                .map_err(|error| CcError::storage("无法读取扫描暂存", error))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| CcError::storage("无法读取扫描暂存", error))?
        };
        let mut upserts = 0usize;
        let mut deletes = 0usize;
        for (relative_path, change_kind, payload) in staging {
            match change_kind.as_str() {
                "upsert" => {
                    let payload = payload.ok_or_else(|| CcError::new("CORRUPT_STAGING", "索引暂存缺少内容"))?;
                    let file: IndexedFile = serde_json::from_str(&payload)
                        .map_err(|error| CcError::new("CORRUPT_STAGING", format!("索引暂存无法解析: {error}")))?;
                    transaction
                        .execute(
                            "DELETE FROM file_index WHERE project_id = ?1 AND relative_path = ?2",
                            params![project_id, relative_path],
                        )
                        .map_err(|error| CcError::storage("无法替换旧索引", error))?;
                    let file_id = uuid::Uuid::new_v4().to_string();
                    transaction
                        .execute(
                            "INSERT INTO file_index(
                                id, project_id, relative_path, size_bytes, mtime_ns, sha256,
                                language, protected_kind, safe_excerpt, indexed_at
                             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, ?9)",
                            params![
                                file_id,
                                project_id,
                                file.relative_path,
                                file.size_bytes as i64,
                                file.mtime_ns as i64,
                                file.sha256,
                                file.language,
                                file.safe_excerpt,
                                now()
                            ],
                        )
                        .map_err(|error| CcError::storage("无法写入文件索引", error))?;
                    for symbol in &file.symbols {
                        transaction
                            .execute(
                                "INSERT OR IGNORE INTO symbols(id, file_id, name, kind, signature, line)
                                 VALUES (?1, ?2, ?3, ?4, '', ?5)",
                                params![
                                    uuid::Uuid::new_v4().to_string(),
                                    file_id,
                                    symbol.name,
                                    symbol.kind,
                                    symbol.line as i64
                                ],
                            )
                            .map_err(|error| CcError::storage("无法写入符号索引", error))?;
                    }
                    upserts += 1;
                }
                "delete" => {
                    deletes += transaction
                        .execute(
                            "DELETE FROM file_index WHERE project_id = ?1 AND relative_path = ?2",
                            params![project_id, relative_path],
                        )
                        .map_err(|error| CcError::storage("无法删除旧索引", error))?;
                }
                _ => return Err(CcError::new("CORRUPT_STAGING", "未知扫描变更类型")),
            }
        }

        if !truncated {
            let current = seen_paths.iter().cloned().collect::<HashSet<_>>();
            let live_paths = {
                let mut statement = transaction
                    .prepare("SELECT relative_path FROM file_index WHERE project_id = ?1")
                    .map_err(|error| CcError::storage("无法核对文件索引", error))?;
                statement
                    .query_map(params![project_id], |row| row.get::<_, String>(0))
                    .map_err(|error| CcError::storage("无法核对文件索引", error))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| CcError::storage("无法核对文件索引", error))?
            };
            for path in live_paths {
                if !current.contains(&path) {
                    deletes += transaction
                        .execute(
                            "DELETE FROM file_index WHERE project_id = ?1 AND relative_path = ?2",
                            params![project_id, path],
                        )
                        .map_err(|error| CcError::storage("无法删除失联索引", error))?;
                }
            }
        }

        card.scan_id = scan_id.to_string();
        card.index_generation = generation;
        card.scan_stats.indexed = upserts;
        card.indexed_at = now();
        transaction
            .execute(
                "UPDATE projects SET index_generation = ?2, last_opened_at = ?3 WHERE id = ?1",
                params![project_id, generation, now()],
            )
            .map_err(|error| CcError::storage("无法更新索引代次", error))?;
        let context_version_id = uuid::Uuid::new_v4().to_string();
        let card_json = serde_json::to_string(card)
            .map_err(|error| CcError::new("SERIALIZE_ERROR", format!("无法序列化上下文卡: {error}")))?;
        let redactions_json = serde_json::to_string(redactions)
            .map_err(|error| CcError::new("SERIALIZE_ERROR", format!("无法序列化脱敏通知: {error}")))?;
        transaction
            .execute(
                "INSERT INTO context_versions(id, project_id, scan_id, index_generation, card_json, redactions_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    context_version_id,
                    project_id,
                    scan_id,
                    generation,
                    card_json,
                    redactions_json,
                    now()
                ],
            )
            .map_err(|error| CcError::storage("无法保存上下文版本", error))?;
        transaction
            .execute(
                "UPDATE scan_runs SET status = 'committed', committed_generation = ?2,
                    seen_count = ?3, changed_count = ?4, deleted_count = ?5, completed_at = ?6
                 WHERE id = ?1",
                params![
                    scan_id,
                    generation,
                    card.scan_stats.seen as i64,
                    upserts as i64,
                    deletes as i64,
                    now()
                ],
            )
            .map_err(|error| CcError::storage("无法提交扫描记录", error))?;
        transaction
            .execute("DELETE FROM scan_staging WHERE scan_id = ?1", params![scan_id])
            .map_err(|error| CcError::storage("无法清理已提交暂存", error))?;
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交扫描事务", error))?;
        Ok(context_version_id)
    }

    pub fn get_latest_context(&self, project_id: &str) -> CcResult<Option<ContextSnapshot>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, card_json, redactions_json FROM context_versions
                 WHERE project_id = ?1 ORDER BY index_generation DESC, created_at DESC LIMIT 1",
                params![project_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(|error| CcError::storage("无法读取上下文卡", error))?;
        match row {
            Some((id, card_json, redactions_json)) => Ok(Some(ContextSnapshot {
                context_version_id: id,
                card: serde_json::from_str(&card_json)
                    .map_err(|error| CcError::new("CORRUPT_CONTEXT", format!("上下文卡无法解析: {error}")))?,
                redactions: serde_json::from_str(&redactions_json).unwrap_or_default(),
            })),
            None => Ok(None),
        }
    }

    pub fn update_latest_context(
        &self,
        project_id: &str,
        card: &ProjectContextCard,
    ) -> CcResult<()> {
        let card_json = serde_json::to_string(card)
            .map_err(|error| CcError::new("SERIALIZE_ERROR", format!("无法序列化上下文卡: {error}")))?;
        let changed = self
            .conn
            .execute(
                "UPDATE context_versions SET card_json = ?2 WHERE id = (
                    SELECT id FROM context_versions WHERE project_id = ?1
                    ORDER BY index_generation DESC, created_at DESC LIMIT 1
                 )",
                params![project_id, card_json],
            )
            .map_err(|error| CcError::storage("无法保存手动编辑的上下文卡", error))?;
        if changed == 0 {
            return Err(CcError::not_found("尚未生成可编辑的上下文卡"));
        }
        Ok(())
    }

    pub fn load_indexed_files(&self, project_id: &str) -> CcResult<Vec<IndexedFile>> {
        let project = self.get_project(project_id)?;
        let rows = {
            let mut statement = self
                .conn
                .prepare(
                    "SELECT id, relative_path, size_bytes, mtime_ns, sha256, language, safe_excerpt
                     FROM file_index WHERE project_id = ?1 ORDER BY relative_path",
                )
                .map_err(|error| CcError::storage("无法读取文件索引", error))?;
            statement
                .query_map(params![project_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                    ))
                })
                .map_err(|error| CcError::storage("无法读取文件索引", error))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| CcError::storage("无法读取文件索引", error))?
        };
        let mut files = Vec::with_capacity(rows.len());
        for (id, relative_path, size_bytes, mtime_ns, sha256, language, safe_excerpt) in rows {
            let symbols = {
                let mut statement = self
                    .conn
                    .prepare("SELECT name, kind, file_id, line FROM symbols WHERE file_id = ?1 ORDER BY line")
                    .map_err(|error| CcError::storage("无法读取符号索引", error))?;
                statement
                    .query_map(params![id], |row| {
                        Ok(SymbolRef {
                            name: row.get(0)?,
                            kind: row.get(1)?,
                            file: relative_path.clone(),
                            line: row.get::<_, i64>(3)? as usize,
                        })
                    })
                    .map_err(|error| CcError::storage("无法读取符号索引", error))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| CcError::storage("无法读取符号索引", error))?
            };
            let absolute_path = Path::new(&project.canonical_path)
                .join(&relative_path)
                .to_string_lossy()
                .to_string();
            files.push(IndexedFile {
                absolute_path,
                relative_path,
                size_bytes: size_bytes as u64,
                mtime_ns: mtime_ns as i128,
                sha256,
                language,
                safe_excerpt,
                symbols,
            });
        }
        Ok(files)
    }

    pub fn save_generation(
        &mut self,
        project_id: &str,
        input: &SaveGenerationInput,
        citations: &[Citation],
        skill_ids: &[String],
    ) -> CcResult<String> {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始保存历史事务", error))?;
        let project_exists: Option<i64> = transaction
            .query_row(
                "SELECT 1 FROM projects WHERE id = ?1",
                params![project_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| CcError::storage("无法核对项目", error))?;
        if project_exists.is_none() {
            return Err(CcError::not_found("未找到生成记录所属项目"));
        }
        let generation_id = uuid::Uuid::new_v4().to_string();
        let created_at = now();
        let context_version_id = input.context_version_id.as_deref().and_then(|id| {
            transaction
                .query_row(
                    "SELECT id FROM context_versions WHERE id = ?1 AND project_id = ?2",
                    params![id, project_id],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
        });
        let model_id = input.model_id.as_deref().and_then(|id| {
            transaction
                .query_row(
                    "SELECT id FROM models WHERE id = ?1",
                    params![id],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
        });
        transaction
            .execute(
                "INSERT INTO generations(
                    id, project_id, model_id, model_label, original_request, context_version_id,
                    prompt_text, heat, status, usage_kind, input_tokens, output_tokens,
                    latency_ms, estimated_cost, created_at, favorite
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0)",
                params![
                    generation_id,
                    project_id,
                    model_id,
                    input.model_label,
                    input.original_request,
                    context_version_id,
                    input.prompt_text,
                    input.heat,
                    input.status,
                    input.usage_kind,
                    input.input_tokens,
                    input.output_tokens,
                    input.latency_ms,
                    input.estimated_cost,
                    created_at
                ],
            )
            .map_err(|error| CcError::storage("无法保存生成记录", error))?;
        for (position, section) in input.sections.iter().enumerate() {
            transaction
                .execute(
                    "INSERT INTO prompt_sections(id, generation_id, position, key, title, body, locked)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        uuid::Uuid::new_v4().to_string(),
                        generation_id,
                        position as i64,
                        section.key,
                        section.title,
                        section.body,
                        section.locked as i64
                    ],
                )
                .map_err(|error| CcError::storage("无法保存提示词段落", error))?;
        }
        let scan_id: Option<String> = context_version_id.as_deref().and_then(|id| {
            transaction
                .query_row(
                    "SELECT scan_id FROM context_versions WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()
                .ok()
                .flatten()
        });
        for citation in citations {
            transaction
                .execute(
                    "INSERT INTO generation_citations(
                        id, generation_id, scan_id, relative_path, start_line, end_line,
                        symbol, excerpt_redacted, excerpt_sha256, score
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        uuid::Uuid::new_v4().to_string(),
                        generation_id,
                        scan_id,
                        citation.relative_path,
                        citation.start_line as i64,
                        citation.end_line as i64,
                        citation.symbol,
                        citation.excerpt,
                        sha256(citation.excerpt.as_bytes()),
                        citation.score
                    ],
                )
                .map_err(|error| CcError::storage("无法保存引用", error))?;
        }
        let mut skill_position = 0usize;
        for skill_id in skill_ids {
            let exists: Option<i64> = transaction
                .query_row(
                    "SELECT 1 FROM skills WHERE id = ?1",
                    params![skill_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| CcError::storage("无法核对丹方", error))?;
            if exists.is_some() {
                transaction
                    .execute(
                        "INSERT OR IGNORE INTO generation_skills(generation_id, skill_id, position, manual)
                         VALUES (?1, ?2, ?3, 0)",
                        params![generation_id, skill_id, skill_position as i64],
                    )
                    .map_err(|error| CcError::storage("无法保存生成所用丹方", error))?;
                skill_position += 1;
            }
        }
        let usage_kind = if input.usage_kind.trim().is_empty() {
            "offline"
        } else {
            &input.usage_kind
        };
        transaction
            .execute(
                "INSERT INTO usage_events(
                    id, model_id, generation_id, usage_kind, input_tokens, output_tokens,
                    estimated_cost, duration_ms, success, error_code, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, NULL, ?9)",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    model_id,
                    generation_id,
                    usage_kind,
                    input.input_tokens,
                    input.output_tokens,
                    input.estimated_cost,
                    input.latency_ms,
                    created_at
                ],
            )
            .map_err(|error| CcError::storage("无法保存用量事件", error))?;
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交历史保存", error))?;
        Ok(generation_id)
    }

    pub fn search_generations(&self, filter: &HistoryFilter) -> CcResult<Vec<GenerationRecord>> {
        let mut sql = String::from(
            "SELECT g.id, g.project_id, p.display_name, g.original_request, g.prompt_text,
                    g.heat, g.model_label, g.usage_kind, g.input_tokens, g.output_tokens,
                    g.latency_ms, g.estimated_cost, g.created_at, g.favorite
             FROM generations g JOIN projects p ON p.id = g.project_id WHERE 1 = 1",
        );
        let mut values: Vec<Value> = Vec::new();
        if let Some(project_id) = &filter.project_id {
            sql.push_str(" AND g.project_id = ?");
            values.push(Value::Text(project_id.clone()));
        }
        if let Some(model) = &filter.model {
            if model == "__offline__" {
                sql.push_str(" AND COALESCE(g.model_label, '') = ''");
            } else {
                sql.push_str(" AND COALESCE(g.model_label, '') = ?");
                values.push(Value::Text(model.clone()));
            }
        }
        if filter.favorite_only {
            sql.push_str(" AND g.favorite = 1");
        }
        if let Some(heat) = &filter.heat {
            sql.push_str(" AND g.heat = ?");
            values.push(Value::Text(heat.clone()));
        }
        if let Some(from) = &filter.from {
            sql.push_str(" AND substr(g.created_at, 1, 10) >= ?");
            values.push(Value::Text(from.clone()));
        }
        if let Some(to) = &filter.to {
            sql.push_str(" AND substr(g.created_at, 1, 10) <= ?");
            values.push(Value::Text(to.clone()));
        }
        if !filter.query.trim().is_empty() {
            sql.push_str(" AND (instr(lower(g.original_request), lower(?)) > 0 OR instr(lower(g.prompt_text), lower(?)) > 0)");
            values.push(Value::Text(filter.query.trim().to_string()));
            values.push(Value::Text(filter.query.trim().to_string()));
        }
        sql.push_str(" ORDER BY g.created_at DESC LIMIT ? OFFSET ?");
        values.push(Value::Integer(filter.limit.clamp(1, 200) as i64));
        values.push(Value::Integer(filter.offset as i64));

        let mut records = {
            let mut statement = self
                .conn
                .prepare(&sql)
                .map_err(|error| CcError::storage("无法搜索历史", error))?;
            statement
                .query_map(params_from_iter(values.iter()), |row| {
                    Ok(GenerationRecord {
                        id: row.get(0)?,
                        project_id: row.get(1)?,
                        project_name: row.get(2)?,
                        original_request: row.get(3)?,
                        prompt_text: row.get(4)?,
                        heat: row.get(5)?,
                        model_label: row.get(6)?,
                        usage_kind: row.get(7)?,
                        input_tokens: row.get(8)?,
                        output_tokens: row.get(9)?,
                        latency_ms: row.get(10)?,
                        estimated_cost: row.get(11)?,
                        created_at: row.get(12)?,
                        favorite: row.get::<_, i64>(13)? != 0,
                        sections: Vec::new(),
                    })
                })
                .map_err(|error| CcError::storage("无法搜索历史", error))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| CcError::storage("无法搜索历史", error))?
        };
        for record in &mut records {
            record.sections = self.load_sections(&record.id)?;
        }
        Ok(records)
    }

    fn load_sections(&self, generation_id: &str) -> CcResult<Vec<PromptSectionValue>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT key, title, body, locked FROM prompt_sections
                 WHERE generation_id = ?1 ORDER BY position",
            )
            .map_err(|error| CcError::storage("无法读取历史段落", error))?;
        statement
            .query_map(params![generation_id], |row| {
                Ok(PromptSectionValue {
                    key: row.get(0)?,
                    title: row.get(1)?,
                    body: row.get(2)?,
                    locked: row.get::<_, i64>(3)? != 0,
                })
            })
            .map_err(|error| CcError::storage("无法读取历史段落", error))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| CcError::storage("无法读取历史段落", error))
    }

    pub fn get_generation(&self, id: &str) -> CcResult<GenerationRecord> {
        let mut records = self.search_generations(&HistoryFilter {
            limit: 1,
            ..HistoryFilter::default()
        })?
        .into_iter()
        .filter(|record| record.id == id)
        .collect::<Vec<_>>();
        if let Some(record) = records.pop() {
            return Ok(record);
        }
        let mut statement = self
            .conn
            .prepare(
                "SELECT g.id, g.project_id, p.display_name, g.original_request, g.prompt_text,
                        g.heat, g.model_label, g.usage_kind, g.input_tokens, g.output_tokens,
                        g.latency_ms, g.estimated_cost, g.created_at, g.favorite
                 FROM generations g JOIN projects p ON p.id = g.project_id WHERE g.id = ?1",
            )
            .map_err(|error| CcError::storage("无法读取历史", error))?;
        let mut record = statement
            .query_row(params![id], |row| {
                Ok(GenerationRecord {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    project_name: row.get(2)?,
                    original_request: row.get(3)?,
                    prompt_text: row.get(4)?,
                    heat: row.get(5)?,
                    model_label: row.get(6)?,
                    usage_kind: row.get(7)?,
                    input_tokens: row.get(8)?,
                    output_tokens: row.get(9)?,
                    latency_ms: row.get(10)?,
                    estimated_cost: row.get(11)?,
                    created_at: row.get(12)?,
                    favorite: row.get::<_, i64>(13)? != 0,
                    sections: Vec::new(),
                })
            })
            .optional()
            .map_err(|error| CcError::storage("无法读取历史", error))?
            .ok_or_else(|| CcError::not_found("未找到历史记录"))?;
        record.sections = self.load_sections(id)?;
        Ok(record)
    }

    pub fn toggle_favorite(&self, id: &str) -> CcResult<bool> {
        let current: Option<i64> = self
            .conn
            .query_row(
                "SELECT favorite FROM generations WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| CcError::storage("无法读取收藏状态", error))?;
        let Some(current) = current else {
            return Err(CcError::not_found("未找到历史记录"));
        };
        let next = current == 0;
        self.conn
            .execute(
                "UPDATE generations SET favorite = ?2 WHERE id = ?1",
                params![id, next as i64],
            )
            .map_err(|error| CcError::storage("无法更新收藏状态", error))?;
        Ok(next)
    }

    pub fn delete_generation(&mut self, id: &str) -> CcResult<()> {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始删除历史事务", error))?;
        let exists: Option<i64> = transaction
            .query_row(
                "SELECT 1 FROM generations WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| CcError::storage("无法读取历史", error))?;
        if exists.is_none() {
            return Err(CcError::not_found("未找到历史记录"));
        }
        for sql in [
            "DELETE FROM generation_skills WHERE generation_id = ?1",
            "DELETE FROM generation_citations WHERE generation_id = ?1",
            "DELETE FROM prompt_sections WHERE generation_id = ?1",
            "UPDATE usage_events SET generation_id = NULL WHERE generation_id = ?1",
            "DELETE FROM generations WHERE id = ?1",
        ] {
            transaction
                .execute(sql, params![id])
                .map_err(|error| CcError::storage("无法删除历史", error))?;
        }
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交历史删除", error))
    }

    pub fn update_generation(
        &mut self,
        id: &str,
        prompt_text: &str,
        sections: &[PromptSectionValue],
    ) -> CcResult<()> {
        if sections.len() != 6
            || sections
                .iter()
                .enumerate()
                .any(|(index, section)| section.key != SectionKey::ALL[index].as_str())
        {
            return Err(CcError::validation("更新历史记录时必须提供固定顺序的六段"));
        }
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始更新历史事务", error))?;
        let changed = transaction
            .execute(
                "UPDATE generations SET prompt_text = ?2 WHERE id = ?1",
                params![id, prompt_text],
            )
            .map_err(|error| CcError::storage("无法更新历史提示词", error))?;
        if changed == 0 {
            return Err(CcError::not_found("未找到历史记录"));
        }
        transaction
            .execute(
                "DELETE FROM prompt_sections WHERE generation_id = ?1",
                params![id],
            )
            .map_err(|error| CcError::storage("无法更新历史段落", error))?;
        for (position, section) in sections.iter().enumerate() {
            transaction
                .execute(
                    "INSERT INTO prompt_sections(id, generation_id, position, key, title, body, locked)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        uuid::Uuid::new_v4().to_string(),
                        id,
                        position as i64,
                        section.key,
                        section.title,
                        section.body,
                        section.locked as i64
                    ],
                )
                .map_err(|error| CcError::storage("无法保存编辑后的提示词段落", error))?;
        }
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交历史编辑", error))
    }

    pub fn export_generation(&self, id: &str, format: &str) -> CcResult<String> {
        let record = self.get_generation(id)?;
        match format {
            "markdown" | "md" => Ok(format!(
                "# {}\n\n- Project: {}\n- Heat: {}\n- Model: {}\n- Created: {}\n\n{}\n",
                record.original_request,
                record.project_name,
                record.heat,
                record.model_label.as_deref().unwrap_or("offline"),
                record.created_at,
                record.prompt_text
            )),
            "json" => serde_json::to_string_pretty(&serde_json::json!({
                "schemaVersion": 1,
                "id": record.id,
                "project": record.project_name,
                "originalRequest": record.original_request,
                "prompt": record.prompt_text,
                "heat": record.heat,
                "model": record.model_label,
                "usageKind": record.usage_kind,
                "createdAt": record.created_at,
                "favorite": record.favorite,
                "sections": record.sections,
            }))
            .map_err(|error| CcError::new("EXPORT_ERROR", format!("无法导出 JSON: {error}"))),
            _ => Err(CcError::validation("导出格式仅支持 markdown 或 json")),
        }
    }

    pub fn list_skills(&self) -> CcResult<Vec<SkillRecord>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT id, name, description, triggers_json, scenarios_json, instruction, source,
                        source_revision, license, version, enabled, priority, builtin, content_hash
                 FROM skills ORDER BY priority, id",
            )
            .map_err(|error| CcError::storage("无法读取丹方", error))?;
        let rows = statement
            .query_map([], row_to_skill)
            .map_err(|error| CcError::storage("无法读取丹方", error))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| CcError::storage("无法读取丹方", error))
    }

    pub fn set_skill_enabled(&self, id: &str, enabled: bool) -> CcResult<()> {
        let changed = self
            .conn
            .execute(
                "UPDATE skills SET enabled = ?2 WHERE id = ?1",
                params![id, enabled as i64],
            )
            .map_err(|error| CcError::storage("无法更新丹方状态", error))?;
        if changed == 0 {
            return Err(CcError::not_found("未找到丹方"));
        }
        Ok(())
    }

    pub fn delete_imported_skill(&self, id: &str) -> CcResult<()> {
        let builtin: Option<i64> = self
            .conn
            .query_row(
                "SELECT builtin FROM skills WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| CcError::storage("无法读取丹方", error))?;
        match builtin {
            None => return Err(CcError::not_found("未找到丹方")),
            Some(1) => {
                return Err(CcError::new(
                    "BUILTIN_SKILL_IMMUTABLE",
                    "内置丹方只能停用，不能删除",
                ));
            }
            Some(_) => {}
        }
        self.conn
            .execute("DELETE FROM skills WHERE id = ?1", params![id])
            .map_err(|error| CcError::storage("无法删除导入丹方", error))?;
        Ok(())
    }

    pub fn reorder_skills(&mut self, ordered_ids: &[String]) -> CcResult<()> {
        let current = self
            .list_skills()?
            .into_iter()
            .map(|skill| skill.id)
            .collect::<HashSet<_>>();
        let requested = ordered_ids.iter().cloned().collect::<HashSet<_>>();
        if current != requested || ordered_ids.len() != current.len() {
            return Err(CcError::validation("丹方排序列表必须完整且不能包含未知丹方"));
        }
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始丹方排序事务", error))?;
        for (index, id) in ordered_ids.iter().enumerate() {
            transaction
                .execute(
                    "UPDATE skills SET priority = ?2 WHERE id = ?1",
                    params![id, ((index + 1) * 10) as i64],
                )
                .map_err(|error| CcError::storage("无法保存丹方顺序", error))?;
        }
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交丹方排序", error))
    }

    pub fn upsert_skill(&self, skill: &SkillRecord) -> CcResult<()> {
        self.conn
            .execute(
                "INSERT INTO skills(
                    id, name, description, triggers_json, scenarios_json, instruction, source,
                    source_revision, license, version, enabled, priority, builtin, imported_at,
                    content_hash
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name, description = excluded.description,
                    triggers_json = excluded.triggers_json, scenarios_json = excluded.scenarios_json,
                    instruction = excluded.instruction, source = excluded.source,
                    source_revision = excluded.source_revision, license = excluded.license,
                    version = excluded.version, enabled = excluded.enabled,
                    priority = excluded.priority, content_hash = excluded.content_hash",
                params![
                    skill.id,
                    skill.name,
                    skill.description,
                    serde_json::to_string(&skill.triggers).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&skill.scenarios).unwrap_or_else(|_| "[]".into()),
                    skill.instruction,
                    skill.source,
                    skill.source_revision,
                    skill.license,
                    skill.version,
                    skill.enabled as i64,
                    skill.priority,
                    skill.builtin as i64,
                    now(),
                    skill.content_hash
                ],
            )
            .map_err(|error| CcError::storage("无法保存丹方", error))?;
        Ok(())
    }

    pub fn save_generation_as_skill(
        &self,
        generation_id: &str,
        name: &str,
        description: &str,
        triggers: &[String],
        scenarios: &[String],
    ) -> CcResult<String> {
        if name.trim().is_empty() {
            return Err(CcError::validation("丹方名称不能为空"));
        }
        let record = self.get_generation(generation_id)?;
        let id = format!("local-{}", uuid::Uuid::new_v4());
        let content_hash = hash_skill(&id, &record.prompt_text);
        let duplicate: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM skills WHERE content_hash = ?1 LIMIT 1",
                params![content_hash],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| CcError::storage("无法核对重复丹方", error))?;
        if let Some(existing) = duplicate {
            return Err(CcError::new(
                "DUPLICATE_SKILL",
                format!("相同内容已保存为丹方 {existing}"),
            ));
        }
        let skill = SkillRecord {
            id: id.clone(),
            name: name.trim().to_string(),
            description: description.trim().to_string(),
            triggers: triggers.to_vec(),
            scenarios: scenarios.to_vec(),
            instruction: record.prompt_text.chars().take(12_000).collect(),
            source: format!("local:{generation_id}"),
            source_revision: None,
            license: "UserProvided".into(),
            version: "1.0.0".into(),
            enabled: true,
            priority: 200,
            builtin: false,
            content_hash,
        };
        self.upsert_skill(&skill)?;
        Ok(id)
    }

    pub fn usage_summary(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        group_by: &str,
    ) -> CcResult<Vec<UsageBucket>> {
        let model_group = group_by == "model";
        let bucket_expr = if model_group {
            "COALESCE(g.model_label, m.display_name, 'unknown')"
        } else {
            "substr(ue.created_at, 1, 10)"
        };
        let sql = format!(
            "SELECT {bucket_expr} AS bucket,
                    COALESCE(g.model_label, m.display_name, 'local/offline') AS model_label,
                    COUNT(*) AS requests,
                    SUM(CASE WHEN ue.success = 1 THEN 1 ELSE 0 END) AS successes,
                    COALESCE(SUM(ue.input_tokens), 0),
                    COALESCE(SUM(ue.output_tokens), 0),
                    COALESCE(AVG(ue.duration_ms), 0),
                    SUM(ue.estimated_cost)
             FROM usage_events ue
             LEFT JOIN generations g ON g.id = ue.generation_id
             LEFT JOIN models m ON m.id = ue.model_id
             WHERE ue.usage_kind <> 'offline'
               AND (?1 IS NULL OR substr(ue.created_at, 1, 10) >= ?1)
               AND (?2 IS NULL OR substr(ue.created_at, 1, 10) <= ?2)
             GROUP BY bucket, model_label
             ORDER BY bucket DESC"
        );
        let mut statement = self
            .conn
            .prepare(&sql)
            .map_err(|error| CcError::storage("无法汇总用量", error))?;
        statement
            .query_map(params![from, to], |row| {
                Ok(UsageBucket {
                    bucket: row.get(0)?,
                    model_label: row.get(1)?,
                    requests: row.get(2)?,
                    successes: row.get(3)?,
                    input_tokens: row.get(4)?,
                    output_tokens: row.get(5)?,
                    average_duration_ms: row.get(6)?,
                    estimated_cost: row.get(7)?,
                })
            })
            .map_err(|error| CcError::storage("无法汇总用量", error))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| CcError::storage("无法汇总用量", error))
    }

    pub fn list_providers(&self) -> CcResult<Vec<ProviderConfig>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT id, provider_kind, preset, display_name, base_url, model_name,
                        keyring_account, enabled, priority, timeout_ms, max_retries,
                        input_cost_per_million, output_cost_per_million, currency, created_at
                 FROM models ORDER BY priority, created_at",
            )
            .map_err(|error| CcError::storage("无法读取模型配置", error))?;
        let rows = statement
            .query_map([], |row| {
                Ok(ProviderConfig {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    preset: row.get(2)?,
                    display_name: row.get(3)?,
                    base_url: row.get(4)?,
                    model_name: row.get(5)?,
                    keyring_account: row.get(6)?,
                    enabled: row.get::<_, i64>(7)? != 0,
                    priority: row.get(8)?,
                    timeout_ms: row.get(9)?,
                    max_retries: row.get(10)?,
                    input_cost_per_million: row.get(11)?,
                    output_cost_per_million: row.get(12)?,
                    currency: row.get(13)?,
                    created_at: row.get(14)?,
                    has_key: row.get::<_, Option<String>>(6)?.is_some(),
                })
            })
            .map_err(|error| CcError::storage("无法读取模型配置", error))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| CcError::storage("无法读取模型配置", error))
    }

    pub fn save_provider(&self, provider: &ProviderConfig) -> CcResult<()> {
        if !matches!(
            provider.kind.as_str(),
            "openai_compatible" | "anthropic" | "gemini" | "ollama"
        ) {
            return Err(CcError::validation("不支持的模型 provider 类型"));
        }
        let created_at = if provider.created_at.trim().is_empty() {
            now()
        } else {
            provider.created_at.clone()
        };
        self.conn
            .execute(
                "INSERT INTO models(
                    id, provider_kind, preset, display_name, base_url, model_name, keyring_account,
                    enabled, priority, timeout_ms, max_retries, input_cost_per_million,
                    output_cost_per_million, currency, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                 ON CONFLICT(id) DO UPDATE SET
                    provider_kind = excluded.provider_kind, preset = excluded.preset,
                    display_name = excluded.display_name, base_url = excluded.base_url,
                    model_name = excluded.model_name, keyring_account = excluded.keyring_account,
                    enabled = excluded.enabled, priority = excluded.priority,
                    timeout_ms = excluded.timeout_ms, max_retries = excluded.max_retries,
                    input_cost_per_million = excluded.input_cost_per_million,
                    output_cost_per_million = excluded.output_cost_per_million,
                    currency = excluded.currency",
                params![
                    provider.id,
                    provider.kind,
                    provider.preset,
                    provider.display_name,
                    provider.base_url,
                    provider.model_name,
                    provider.keyring_account,
                    provider.enabled as i64,
                    provider.priority,
                    provider.timeout_ms,
                    provider.max_retries,
                    provider.input_cost_per_million,
                    provider.output_cost_per_million,
                    provider.currency,
                    created_at
                ],
            )
            .map_err(|error| CcError::storage("无法保存模型配置", error))?;
        Ok(())
    }

    pub fn delete_provider(&self, id: &str) -> CcResult<()> {
        let changed = self
            .conn
            .execute("DELETE FROM models WHERE id = ?1", params![id])
            .map_err(|error| CcError::storage("无法删除模型配置", error))?;
        if changed == 0 {
            return Err(CcError::not_found("未找到模型配置"));
        }
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> CcResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| CcError::storage("无法读取设置", error))
    }

    pub fn set_setting(&self, key: &str, value: &str) -> CcResult<()> {
        self.conn
            .execute(
                "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, value, now()],
            )
            .map_err(|error| CcError::storage("无法保存设置", error))?;
        Ok(())
    }

    pub fn clear_all_project_data(&mut self) -> CcResult<()> {
        let project_ids = {
            let mut statement = self
                .conn
                .prepare("SELECT id FROM projects")
                .map_err(|error| CcError::storage("无法读取项目", error))?;
            statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|error| CcError::storage("无法读取项目", error))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| CcError::storage("无法读取项目", error))?
        };
        for project_id in project_ids {
            self.remove_project(&project_id)?;
        }
        Ok(())
    }

    pub fn clear_all_user_data(&mut self) -> CcResult<()> {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| CcError::storage("无法开始清空本地数据事务", error))?;
        for sql in [
            "DELETE FROM usage_events",
            "DELETE FROM generation_skills",
            "DELETE FROM generation_citations",
            "DELETE FROM prompt_sections",
            "DELETE FROM symbols",
            "DELETE FROM file_index",
            "DELETE FROM context_versions",
            "DELETE FROM scan_staging",
            "DELETE FROM scan_runs",
            "DELETE FROM generations",
            "DELETE FROM projects",
            "DELETE FROM models",
            "DELETE FROM skills WHERE builtin = 0",
            "DELETE FROM settings",
        ] {
            transaction
                .execute(sql, [])
                .map_err(|error| CcError::storage("无法清空本地数据", error))?;
        }
        transaction
            .commit()
            .map_err(|error| CcError::storage("无法提交本地数据清理", error))?;
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")
            .map_err(|error| CcError::storage("无法压缩清理后的本地数据库", error))?;
        Ok(())
    }
}

fn row_to_skill(row: &rusqlite::Row<'_>) -> rusqlite::Result<SkillRecord> {
    let triggers_json: String = row.get(3)?;
    let scenarios_json: String = row.get(4)?;
    Ok(SkillRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        triggers: serde_json::from_str(&triggers_json).unwrap_or_default(),
        scenarios: serde_json::from_str(&scenarios_json).unwrap_or_default(),
        instruction: row.get(5)?,
        source: row.get(6)?,
        source_revision: row.get(7)?,
        license: row.get(8)?,
        version: row.get(9)?,
        enabled: row.get::<_, i64>(10)? != 0,
        priority: row.get(11)?,
        builtin: row.get::<_, i64>(12)? != 0,
        content_hash: row.get(13)?,
    })
}

fn sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn history_input() -> SaveGenerationInput {
        SaveGenerationInput {
            original_request: "美化登录页".into(),
            context_version_id: None,
            prompt_text: "## 1. 目标\n\n测试历史".into(),
            heat: "standard".into(),
            status: "complete".into(),
            model_id: None,
            model_label: None,
            usage_kind: "offline".into(),
            input_tokens: 0,
            output_tokens: 0,
            latency_ms: 3,
            estimated_cost: None,
            sections: vec![PromptSectionValue {
                key: "goal".into(),
                title: "目标".into(),
                body: "测试历史".into(),
                locked: false,
            }],
        }
    }

    #[test]
    fn migrates_in_memory_and_seeds_skills() {
        let db = Database::open_in_memory().expect("open db");
        let skills = db.list_skills().expect("skills");
        assert!(skills.iter().any(|skill| skill.id == "builtin-pstack"));
        let version: i64 = db
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
    }

    #[test]
    fn scan_commit_is_atomic_and_deletes_removed_files() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("project");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"scripts":{"test":"vitest"},"dependencies":{"react":"^19.0.0"}}"#,
        )
        .unwrap();
        fs::write(root.join("src/Login.tsx"), "export function Login() { return null; }").unwrap();

        let mut db = Database::open_in_memory().unwrap();
        let canonical = root.canonicalize().unwrap().to_string_lossy().to_string();
        let project = db.register_project(&canonical, "demo").unwrap();
        let first = db.refresh_project(&project.id).unwrap();
        assert_eq!(first.card.index_generation, 1);
        assert!(db.load_indexed_files(&project.id).unwrap().iter().any(|file| file.relative_path == "src/Login.tsx"));

        fs::remove_file(root.join("src/Login.tsx")).unwrap();
        let second = db.refresh_project(&project.id).unwrap();
        assert_eq!(second.card.index_generation, 2);
        assert!(db.load_indexed_files(&project.id).unwrap().iter().all(|file| file.relative_path != "src/Login.tsx"));

        let runs: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM scan_runs WHERE status = 'committed'", [], |row| row.get(0))
            .unwrap();
        assert_eq!(runs, 2);
        let staged: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM scan_staging", [], |row| row.get(0))
            .unwrap();
        assert_eq!(staged, 0);
    }

    #[test]
    fn abandoned_scan_does_not_change_committed_index() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("project");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("README.md"), "# Demo").unwrap();
        let mut db = Database::open_in_memory().unwrap();
        let canonical = root.canonicalize().unwrap().to_string_lossy().to_string();
        let project = db.register_project(&canonical, "demo").unwrap();
        db.refresh_project(&project.id).unwrap();

        let scan_id = db.begin_scan(&project.id, 1).unwrap();
        db.conn
            .execute(
                "INSERT INTO scan_staging(scan_id, relative_path, change_kind, payload_json) VALUES (?1, 'ghost.ts', 'delete', NULL)",
                params![scan_id],
            )
            .unwrap();
        assert_eq!(db.recover_abandoned_scans().unwrap(), 1);
        let status: String = db
            .conn
            .query_row("SELECT status FROM scan_runs WHERE id = ?1", params![scan_id], |row| row.get(0))
            .unwrap();
        assert_eq!(status, "abandoned");
        assert_eq!(db.load_indexed_files(&project.id).unwrap().len(), 1);
    }

    #[test]
    fn history_search_favorite_export_and_delete_work() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("project");
        fs::create_dir_all(&root).unwrap();
        let mut db = Database::open_in_memory().unwrap();
        let canonical = root.canonicalize().unwrap().to_string_lossy().to_string();
        let project = db.register_project(&canonical, "demo").unwrap();
        db.refresh_project(&project.id).unwrap();
        let id = db.save_generation(&project.id, &history_input(), &[], &[]).unwrap();

        let results = db
            .search_generations(&HistoryFilter {
                query: "登录".into(),
                ..HistoryFilter::default()
            })
            .unwrap();
        assert_eq!(results.len(), 1);
        assert!(db.toggle_favorite(&id).unwrap());
        assert_eq!(
            db.search_generations(&HistoryFilter {
                favorite_only: true,
                ..HistoryFilter::default()
            })
            .unwrap()
            .len(),
            1
        );
        let markdown = db.export_generation(&id, "markdown").unwrap();
        assert!(markdown.contains("测试历史"));
        let json = db.export_generation(&id, "json").unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["sections"].as_array().unwrap().len(), 1);
        db.delete_generation(&id).unwrap();
        assert!(db.get_generation(&id).is_err());
    }

    #[test]
    fn read_only_connection_reads_committed_context_and_rejects_writes() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("project");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("README.md"), "# Read only fixture").unwrap();
        let database_path = temp.path().join("cc.db");
        let project_id = {
            let mut db = Database::open(&database_path).unwrap();
            let canonical = root.canonicalize().unwrap().to_string_lossy().to_string();
            let project = db.register_project(&canonical, "readonly").unwrap();
            db.refresh_project(&project.id).unwrap();
            db.set_setting("sample", "value").unwrap();
            project.id
        };
        let readonly = Database::open_read_only(&database_path).unwrap();
        assert!(readonly.get_project(&project_id).is_ok());
        assert!(readonly.get_latest_context(&project_id).unwrap().is_some());
        assert_eq!(readonly.get_setting("sample").unwrap().as_deref(), Some("value"));
        assert!(readonly.set_setting("sample", "changed").is_err());
    }

    #[test]
    fn clear_all_user_data_keeps_builtin_skills_only() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("project");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("README.md"), "# Clear fixture").unwrap();
        let database_path = temp.path().join("cc.db");
        {
            let mut db = Database::open(&database_path).unwrap();
            let canonical = root.canonicalize().unwrap().to_string_lossy().to_string();
            let project = db.register_project(&canonical, "clear").unwrap();
            db.refresh_project(&project.id).unwrap();
            db.save_generation(&project.id, &history_input(), &[], &[]).unwrap();
            db.set_setting("sample", "value").unwrap();
            let mut imported = builtin_skills().remove(0);
            imported.id = "local-clear-test".into();
            imported.builtin = false;
            imported.name = "Local clear test".into();
            db.upsert_skill(&imported).unwrap();
        }
        let mut db = Database::open(&database_path).unwrap();
        db.clear_all_user_data().unwrap();
        assert!(db.list_recent_projects(10).unwrap().is_empty());
        assert!(db.search_generations(&HistoryFilter::default()).unwrap().is_empty());
        assert!(db.list_providers().unwrap().is_empty());
        assert!(db.get_setting("sample").unwrap().is_none());
        let skills = db.list_skills().unwrap();
        assert!(skills.iter().all(|skill| skill.builtin));
        assert!(!skills.iter().any(|skill| skill.id == "local-clear-test"));
    }

    #[test]
    fn edited_sections_are_persisted_without_overwriting_generation_metadata() {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("project");
        fs::create_dir_all(&root).unwrap();
        let mut db = Database::open_in_memory().unwrap();
        let canonical = root.canonicalize().unwrap().to_string_lossy().to_string();
        let project = db.register_project(&canonical, "edit").unwrap();
        db.refresh_project(&project.id).unwrap();
        let id = db.save_generation(&project.id, &history_input(), &[], &[]).unwrap();
        let sections = SectionKey::ALL
            .iter()
            .enumerate()
            .map(|(index, key)| PromptSectionValue {
                key: key.as_str().into(),
                title: key.title_zh().into(),
                body: format!("edited-{index}"),
                locked: index == 0,
            })
            .collect::<Vec<_>>();
        db.update_generation(&id, "edited prompt", &sections).unwrap();
        let record = db.get_generation(&id).unwrap();
        assert_eq!(record.prompt_text, "edited prompt");
        assert_eq!(record.original_request, "美化登录页");
        assert_eq!(record.sections.len(), 6);
        assert_eq!(record.sections[0].body, "edited-0");
        assert!(record.sections[0].locked);
    }
}
