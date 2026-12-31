use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path};
use std::time::Duration;

use cc_core::{CcError, CcResult, SkillRecord};
use reqwest::Client;
use reqwest::header::{ACCEPT, HeaderValue, USER_AGENT};
use reqwest::redirect::Policy;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::time::{Instant, timeout_at};
use url::Url;
use walkdir::WalkDir;
use zip::ZipArchive;

const MAX_SKILL_FILES: usize = 200;
const MAX_SKILL_FILE_BYTES: u64 = 256 * 1024;
const MAX_SKILL_TOTAL_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 8_192;
const MAX_ARCHIVE_UNCOMPRESSED_BYTES: u64 = 160 * 1024 * 1024;
pub(crate) const GITHUB_IMPORT_TIMEOUT: Duration = Duration::from_secs(180);
const GITHUB_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const GITHUB_READ_TIMEOUT: Duration = Duration::from_secs(20);
const MANIFEST_READ_CHUNK_BYTES: usize = 16 * 1024;
const MAX_FRONTMATTER_BYTES: usize = 64 * 1024;
const MAX_INSTRUCTION_CHARS: usize = 12_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillImportStage {
    Downloading,
    Validating,
    Extracting,
    Importing,
}

#[derive(Debug)]
struct ManifestCandidate {
    index: usize,
    relative: String,
}

#[derive(Debug, Clone, Copy)]
struct RawArchiveSummary {
    entries: usize,
    declared_bytes: u64,
    has_duplicate_names: bool,
}

#[derive(Debug, Clone)]
struct ParsedSkill {
    name: String,
    description: String,
    triggers: Vec<String>,
    scenarios: Vec<String>,
    instruction: String,
    license: Option<String>,
    version: String,
    content_hash: String,
}

#[derive(Debug, Clone)]
struct GitHubSource {
    owner: String,
    repo: String,
    revision: Option<String>,
    subdirectory: Option<String>,
}

pub fn import_local_folder(raw_path: &str) -> CcResult<SkillRecord> {
    if raw_path.trim().is_empty() {
        return Err(CcError::validation("丹方文件夹路径不能为空"));
    }
    let root = fs::canonicalize(raw_path)
        .map_err(|error| CcError::io("无法读取丹方文件夹", error))?;
    if !root.is_dir() {
        return Err(CcError::validation("丹方导入路径必须是文件夹"));
    }
    let metadata = fs::symlink_metadata(&root)
        .map_err(|error| CcError::io("无法读取丹方文件夹信息", error))?;
    if metadata.file_type().is_symlink() {
        return Err(CcError::new("SKILL_SYMLINK_REJECTED", "丹方文件夹不能是符号链接"));
    }

    let mut files = 0usize;
    let mut total_bytes = 0u64;
    for entry in WalkDir::new(&root).follow_links(false).max_depth(20) {
        let entry = entry.map_err(|error| CcError::io("无法遍历丹方文件夹", error))?;
        if entry.path() == root {
            continue;
        }
        let file_type = entry.file_type();
        if file_type.is_symlink() {
            return Err(CcError::new(
                "SKILL_SYMLINK_REJECTED",
                "丹方文件夹包含符号链接，已拒绝导入",
            ));
        }
        if file_type.is_dir() {
            continue;
        }
        if !file_type.is_file() {
            return Err(CcError::new(
                "SKILL_UNSUPPORTED_ENTRY",
                "丹方文件夹包含非普通文件，已拒绝导入",
            ));
        }
        files += 1;
        if files > MAX_SKILL_FILES {
            return Err(CcError::new(
                "SKILL_FILE_LIMIT",
                format!("丹方文件夹最多允许 {MAX_SKILL_FILES} 个文件"),
            ));
        }
        let size = entry
            .metadata()
            .map_err(|error| CcError::io("无法读取丹方文件信息", error))?
            .len();
        if size > MAX_SKILL_FILE_BYTES {
            return Err(CcError::new(
                "SKILL_FILE_TOO_LARGE",
                format!("单个丹方文件不能超过 {} KiB", MAX_SKILL_FILE_BYTES / 1024),
            ));
        }
        total_bytes = total_bytes.saturating_add(size);
        if total_bytes > MAX_SKILL_TOTAL_BYTES {
            return Err(CcError::new(
                "SKILL_TOTAL_TOO_LARGE",
                format!("丹方总大小不能超过 {} MiB", MAX_SKILL_TOTAL_BYTES / 1024 / 1024),
            ));
        }
    }

    let manifest_path = root.join("SKILL.md");
    let manifest_metadata = fs::symlink_metadata(&manifest_path).map_err(|_| {
        CcError::new("SKILL_MANIFEST_MISSING", "文件夹根部缺少 SKILL.md")
    })?;
    if manifest_metadata.file_type().is_symlink() || !manifest_metadata.is_file() {
        return Err(CcError::new(
            "SKILL_MANIFEST_INVALID",
            "SKILL.md 必须是普通文件且不能是符号链接",
        ));
    }
    let bytes = fs::read(&manifest_path)
        .map_err(|error| CcError::io("无法读取 SKILL.md", error))?;
    if bytes.len() as u64 > MAX_SKILL_FILE_BYTES {
        return Err(CcError::new("SKILL_FILE_TOO_LARGE", "SKILL.md 超过 256 KiB"));
    }
    let parsed = parse_skill_markdown(&bytes)?;
    let id = format!("local-{}", parsed.content_hash[..16].to_string());
    let source = format!("local:{}", root.to_string_lossy());
    Ok(to_record(
        id,
        parsed,
        source,
        None,
        None,
        false,
    ))
}

pub async fn import_github<F>(
    raw_url: &str,
    requested_revision: Option<&str>,
    prefer: Option<&str>,
    on_progress: F,
) -> CcResult<SkillRecord>
where
    F: Fn(SkillImportStage) + Sync,
{
    let deadline = Instant::now() + GITHUB_IMPORT_TIMEOUT;
    timeout_at(
        deadline,
        import_github_until(
            raw_url,
            requested_revision,
            prefer,
            deadline,
            &on_progress,
        ),
    )
    .await
    .map_err(|_| import_timeout_error())?
}

async fn import_github_until<F>(
    raw_url: &str,
    requested_revision: Option<&str>,
    prefer: Option<&str>,
    deadline: Instant,
    on_progress: &F,
) -> CcResult<SkillRecord>
where
    F: Fn(SkillImportStage) + Sync,
{
    on_progress(SkillImportStage::Downloading);
    let source = parse_github_url(raw_url, requested_revision)?;
    let client = github_client()?;
    ensure_import_deadline(Some(deadline))?;

    let api_base = format!(
        "https://api.github.com/repos/{}/{}",
        source.owner, source.repo
    );
    let repository = get_json(&client, &api_base, deadline).await?;
    let default_branch = repository
        .get("default_branch")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| CcError::new("GITHUB_INVALID_RESPONSE", "GitHub 未返回默认分支"))?;
    let revision = source.revision.as_deref().unwrap_or(default_branch);
    validate_revision(revision)?;
    let mut commit_url = Url::parse(&format!("{api_base}/commits/"))
        .map_err(|_| CcError::new("GITHUB_INVALID_URL", "无法构造提交查询地址"))?;
    commit_url
        .path_segments_mut()
        .map_err(|_| CcError::new("GITHUB_INVALID_URL", "无法构造提交查询地址"))?
        .push(revision);
    let commit = get_json(&client, commit_url.as_str(), deadline).await?;
    let commit_sha = commit
        .get("sha")
        .and_then(Value::as_str)
        .filter(|value| is_hex_commit(value))
        .ok_or_else(|| CcError::new("GITHUB_INVALID_RESPONSE", "GitHub 未返回完整提交 SHA"))?
        .to_string();

    let archive_url = format!(
        "https://codeload.github.com/{}/{}/zip/{commit_sha}",
        source.owner, source.repo
    );
    let archive = get_limited_bytes(&client, &archive_url, MAX_ARCHIVE_BYTES, deadline).await?;
    ensure_import_deadline(Some(deadline))?;
    on_progress(SkillImportStage::Validating);
    let (manifest, selected_subdirectory) = extract_manifest_from_zip_until(
        &archive,
        source.subdirectory.as_deref(),
        &source.repo,
        &commit_sha,
        prefer,
        Some(deadline),
        &|| on_progress(SkillImportStage::Extracting),
    )?;
    ensure_import_deadline(Some(deadline))?;
    on_progress(SkillImportStage::Importing);
    let parsed = parse_skill_markdown(&manifest)?;
    let resolved_subdirectory = selected_subdirectory
        .as_deref()
        .or(source.subdirectory.as_deref());
    if parsed.license.is_none() {
        let repository_license = repository
            .get("license")
            .and_then(|license| license.get("spdx_id"))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty() && *value != "NOASSERTION")
            .map(ToString::to_string);
        if repository_license.is_some() {
            let mut parsed = parsed;
            parsed.license = repository_license;
            ensure_import_deadline(Some(deadline))?;
            return finish_github_record(parsed, &source, &commit_sha, resolved_subdirectory);
        }
    }
    ensure_import_deadline(Some(deadline))?;
    finish_github_record(parsed, &source, &commit_sha, resolved_subdirectory)
}

fn finish_github_record(
    parsed: ParsedSkill,
    source: &GitHubSource,
    commit_sha: &str,
    subdirectory: Option<&str>,
) -> CcResult<SkillRecord> {
    let id = format!(
        "github-{}-{}-{}",
        sanitize_id_component(&source.owner),
        sanitize_id_component(&source.repo),
        &parsed.content_hash[..12]
    );
    let mut source_url = format!(
        "https://github.com/{}/{}/tree/{commit_sha}",
        source.owner, source.repo
    );
    if let Some(subdirectory) = subdirectory {
        source_url.push('/');
        source_url.push_str(subdirectory);
    }
    Ok(to_record(
        id,
        parsed,
        source_url,
        Some(commit_sha.to_string()),
        None,
        false,
    ))
}

fn to_record(
    id: String,
    parsed: ParsedSkill,
    source: String,
    source_revision: Option<String>,
    priority: Option<i64>,
    builtin: bool,
) -> SkillRecord {
    SkillRecord {
        id,
        name: parsed.name,
        description: parsed.description,
        triggers: parsed.triggers,
        scenarios: parsed.scenarios,
        instruction: parsed.instruction,
        source,
        source_revision,
        license: parsed.license.unwrap_or_else(|| "Unknown".into()),
        version: parsed.version,
        enabled: true,
        priority: priority.unwrap_or(150),
        builtin,
        content_hash: parsed.content_hash,
    }
}

fn parse_skill_markdown(bytes: &[u8]) -> CcResult<ParsedSkill> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| CcError::new("SKILL_INVALID_UTF8", "SKILL.md 必须是 UTF-8 文本"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.len() > MAX_SKILL_FILE_BYTES as usize {
        return Err(CcError::new("SKILL_FILE_TOO_LARGE", "SKILL.md 超过 256 KiB"));
    }
    let mut lines = text.lines();
    let first = lines
        .next()
        .ok_or_else(|| CcError::new("SKILL_MANIFEST_INVALID", "SKILL.md 为空"))?;
    if first.trim() != "---" {
        return Err(CcError::new(
            "SKILL_FRONTMATTER_MISSING",
            "SKILL.md 必须以 YAML frontmatter 开头",
        ));
    }
    let mut frontmatter = Vec::new();
    let mut body_start = None;
    let mut offset = first.len() + 1;
    let mut frontmatter_bytes = 0usize;
    for line in text[offset..].split_inclusive('\n') {
        if line.trim() == "---" {
            body_start = Some(offset + line.len());
            break;
        }
        frontmatter_bytes += line.len();
        if frontmatter_bytes > MAX_FRONTMATTER_BYTES {
            return Err(CcError::new(
                "SKILL_FRONTMATTER_TOO_LARGE",
                "SKILL.md frontmatter 超过 64 KiB",
            ));
        }
        frontmatter.push(line.trim_end_matches(['\r', '\n']));
        offset += line.len();
    }
    let body_start = body_start.ok_or_else(|| {
        CcError::new("SKILL_FRONTMATTER_INVALID", "SKILL.md frontmatter 缺少结束分隔符")
    })?;
    let fields = parse_frontmatter(&frontmatter)?;
    let name = field_string(&fields, "name")
        .ok_or_else(|| CcError::new("SKILL_FIELD_MISSING", "SKILL.md 缺少 name"))?;
    let description = field_string(&fields, "description")
        .ok_or_else(|| CcError::new("SKILL_FIELD_MISSING", "SKILL.md 缺少 description"))?;
    if name.chars().count() > 120 {
        return Err(CcError::validation("丹方名称不能超过 120 个字符"));
    }
    if description.chars().count() > 2_000 {
        return Err(CcError::validation("丹方说明不能超过 2000 个字符"));
    }
    let mut triggers = field_list(&fields, "triggers")?;
    if triggers.is_empty() {
        triggers.push(name.to_lowercase());
    }
    triggers.retain(|trigger| !trigger.trim().is_empty());
    triggers.sort();
    triggers.dedup();
    if triggers.len() > 64 {
        return Err(CcError::validation("丹方触发词不能超过 64 个"));
    }
    let mut scenarios = field_list(&fields, "scenarios")?;
    scenarios.retain(|scenario| !scenario.trim().is_empty());
    if scenarios.len() > 64 {
        return Err(CcError::validation("丹方适用场景不能超过 64 个"));
    }
    let instruction = text[body_start..].trim().to_string();
    if instruction.is_empty() {
        return Err(CcError::validation("SKILL.md 正文不能为空"));
    }
    let instruction = instruction.chars().take(MAX_INSTRUCTION_CHARS).collect();
    let license = field_string(&fields, "license")
        .filter(|value| !value.is_empty() && value != "Unknown")
        .map(|value| truncate_chars(&value, 120));
    let version = field_string(&fields, "version")
        .filter(|value| !value.is_empty())
        .map(|value| truncate_chars(&value, 40))
        .unwrap_or_else(|| "1.0.0".into());
    let content_hash = sha256_hex(bytes);
    Ok(ParsedSkill {
        name: truncate_chars(&name, 120),
        description: truncate_chars(&description, 2_000),
        triggers,
        scenarios,
        instruction,
        license,
        version,
        content_hash,
    })
}

#[derive(Debug, Default)]
struct Frontmatter {
    values: BTreeMap<String, String>,
    lists: BTreeMap<String, Vec<String>>,
}

fn parse_frontmatter(lines: &[&str]) -> CcResult<Frontmatter> {
    let mut parsed = Frontmatter::default();
    let mut index = 0usize;
    while index < lines.len() {
        let raw = lines[index];
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            index += 1;
            continue;
        }
        if raw.starts_with(' ') || raw.starts_with('\t') {
            return Err(CcError::new(
                "SKILL_FRONTMATTER_INVALID",
                format!("frontmatter 第 {} 行缩进无效", index + 1),
            ));
        }
        let (key, value) = raw.split_once(':').ok_or_else(|| {
            CcError::new(
                "SKILL_FRONTMATTER_INVALID",
                format!("frontmatter 第 {} 行缺少冒号", index + 1),
            )
        })?;
        let key = key.trim().to_lowercase();
        let value = value.trim();
        if !key
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '-')
        {
            return Err(CcError::new("SKILL_FRONTMATTER_INVALID", "frontmatter 字段名无效"));
        }
        if !matches!(
            key.as_str(),
            "name" | "description" | "triggers" | "scenarios" | "license" | "version"
        ) {
            index += 1;
            while index < lines.len() {
                let next = lines[index];
                if next.trim().is_empty()
                    || next.starts_with(' ')
                    || next.starts_with('\t')
                    || next.trim_start().starts_with("- ")
                {
                    index += 1;
                } else {
                    break;
                }
            }
            continue;
        }
        if matches!(value, ">" | "|" | ">-" | "|-") {
            let folded = value.starts_with('>');
            let mut block = Vec::new();
            index += 1;
            while index < lines.len() {
                let next = lines[index];
                if !next.starts_with(' ') && !next.starts_with('\t') {
                    break;
                }
                block.push(next.trim());
                index += 1;
            }
            parsed.values.insert(
                key,
                if folded {
                    block.join(" ")
                } else {
                    block.join("\n")
                },
            );
            continue;
        }
        if value.is_empty() {
            let mut items = Vec::new();
            index += 1;
            while index < lines.len() {
                let next = lines[index];
                let trimmed = next.trim();
                if trimmed.is_empty() {
                    index += 1;
                    continue;
                }
                if !next.starts_with(' ') && !next.starts_with('\t') {
                    break;
                }
                let Some(item) = trimmed.strip_prefix('-') else {
                    return Err(CcError::new(
                        "SKILL_FRONTMATTER_INVALID",
                        "列表字段只能包含以短横线开头的条目",
                    ));
                };
                items.push(unquote(item.trim()).to_string());
                index += 1;
            }
            parsed.lists.insert(key, items);
            continue;
        }
        if value.starts_with('[') {
            parsed.lists.insert(key, parse_inline_list(value)?);
        } else {
            parsed
                .values
                .insert(key, unquote(strip_inline_comment(value)).to_string());
        }
        index += 1;
    }
    Ok(parsed)
}

fn field_string(fields: &Frontmatter, key: &str) -> Option<String> {
    fields
        .values
        .get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn field_list(fields: &Frontmatter, key: &str) -> CcResult<Vec<String>> {
    if let Some(values) = fields.lists.get(key) {
        return Ok(values.clone());
    }
    Ok(Vec::new())
}

fn parse_inline_list(raw: &str) -> CcResult<Vec<String>> {
    let inner = raw
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| CcError::new("SKILL_FRONTMATTER_INVALID", "列表格式无效"))?;
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut escaped = false;
    for character in inner.chars() {
        if escaped {
            current.push(character);
            escaped = false;
            continue;
        }
        if character == '\\' && quote == Some('"') {
            escaped = true;
            continue;
        }
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            } else {
                current.push(character);
            }
            continue;
        }
        if character == '\'' || character == '"' {
            quote = Some(character);
        } else if character == ',' {
            items.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(character);
        }
    }
    if quote.is_some() {
        return Err(CcError::new("SKILL_FRONTMATTER_INVALID", "列表字符串缺少结束引号"));
    }
    items.push(current.trim().to_string());
    Ok(items)
}

fn strip_inline_comment(value: &str) -> &str {
    let mut quote = None;
    let mut previous_space = false;
    for (index, character) in value.char_indices() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
        } else if character == '\'' || character == '"' {
            quote = Some(character);
        } else if character == '#' && previous_space {
            return value[..index].trim_end();
        }
        previous_space = character.is_whitespace();
    }
    value
}

fn unquote(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.len() >= 2 {
        let first = trimmed.as_bytes()[0] as char;
        let last = trimmed.as_bytes()[trimmed.len() - 1] as char;
        if (first == '"' && last == '"') || (first == '\'' && last == '\'') {
            return &trimmed[1..trimmed.len() - 1];
        }
    }
    trimmed
}

fn parse_github_url(raw: &str, explicit_revision: Option<&str>) -> CcResult<GitHubSource> {
    let url = Url::parse(raw.trim())
        .map_err(|_| CcError::new("GITHUB_INVALID_URL", "GitHub 地址格式无效"))?;
    if url.scheme() != "https" || url.host_str() != Some("github.com") {
        return Err(CcError::new(
            "GITHUB_URL_REJECTED",
            "GitHub 导入只允许 https://github.com 地址",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CcError::new(
            "URL_CONTAINS_CREDENTIAL",
            "GitHub 地址不能包含凭据",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(CcError::validation("GitHub 地址不能包含查询参数或片段"));
    }
    let segments = url
        .path_segments()
        .ok_or_else(|| CcError::validation("GitHub 地址缺少仓库路径"))?
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    if segments.len() < 2 {
        return Err(CcError::validation("GitHub 地址需要包含 owner/repo"));
    }
    let owner = segments[0].to_string();
    let repo = segments[1].trim_end_matches(".git").to_string();
    if !is_github_component(&owner) || !is_github_component(&repo) {
        return Err(CcError::validation("GitHub owner 或 repo 名称无效"));
    }
    let mut revision = explicit_revision
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string);
    if let Some(value) = revision.as_deref() {
        validate_revision(value)?;
    }
    let mut subdirectory = None;
    if segments.get(2) == Some(&"tree") {
        if segments.len() < 4 {
            return Err(CcError::validation("GitHub tree 地址缺少 revision"));
        }
        if revision.is_none() {
            revision = Some(segments[3].to_string());
            validate_revision(segments[3])?;
        }
        let start = 4;
        if segments.len() > start {
            let joined = segments[start..].join("/");
            validate_relative_subdir(&joined)?;
            subdirectory = Some(joined);
        }
    } else if segments.len() > 2 {
        return Err(CcError::validation(
            "GitHub 地址只接受仓库根地址或 tree 子目录地址",
        ));
    }
    Ok(GitHubSource {
        owner,
        repo,
        revision,
        subdirectory,
    })
}

pub(crate) fn github_repo_key(raw: &str) -> CcResult<String> {
    let source = parse_github_url(raw, None)?;
    Ok(format!(
        "{}/{}",
        source.owner.to_ascii_lowercase(),
        source.repo.to_ascii_lowercase()
    ))
}

fn github_client() -> CcResult<Client> {
    Client::builder()
        .redirect(Policy::none())
        .connect_timeout(GITHUB_CONNECT_TIMEOUT)
        .read_timeout(GITHUB_READ_TIMEOUT)
        .build()
        .map_err(|error| CcError::new("GITHUB_CLIENT_ERROR", format!("无法创建下载客户端: {error}")))
}

fn is_github_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value != "."
        && value != ".."
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
}

fn validate_revision(value: &str) -> CcResult<()> {
    if value.is_empty()
        || value.len() > 100
        || value.starts_with('.')
        || !value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
    {
        return Err(CcError::validation(
            "revision 只允许字母、数字、点、短横线和下划线",
        ));
    }
    Ok(())
}

fn validate_relative_subdir(value: &str) -> CcResult<()> {
    if value.is_empty() || value.len() > 500 {
        return Err(CcError::validation("GitHub 子目录路径无效"));
    }
    for component in Path::new(value).components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(CcError::new(
                "SKILL_PATH_TRAVERSAL",
                "GitHub 子目录路径不能包含绝对路径或上级目录",
            ));
        }
    }
    Ok(())
}

pub(crate) fn import_timeout_error() -> CcError {
    CcError::new(
        "SKILL_IMPORT_TIMEOUT",
        format!(
            "丹方导入超过 {} 秒安全时限，已停止",
            GITHUB_IMPORT_TIMEOUT.as_secs()
        ),
    )
    .retryable()
    .with_recovery("请检查网络和本地状态后重试；若内容已入库，再次导入会提示重复。")
}

fn ensure_import_deadline_at(deadline: Option<Instant>, now: Instant) -> CcResult<()> {
    if deadline.is_some_and(|deadline| now >= deadline) {
        Err(import_timeout_error())
    } else {
        Ok(())
    }
}

pub(crate) fn ensure_import_deadline(deadline: Option<Instant>) -> CcResult<()> {
    ensure_import_deadline_at(deadline, Instant::now())
}

fn archive_too_large_error(limit: u64) -> CcError {
    CcError::new(
        "GITHUB_ARCHIVE_TOO_LARGE",
        format!("GitHub 仓库归档超过 {} MiB 安全上限，已停止导入", limit / 1024 / 1024),
    )
    .with_recovery("请移除仓库中的大型媒体和构建产物后重试，或将所需丹方保存为本地文件夹后使用本地导入。")
}

fn archive_invalid_error(message: &str) -> CcError {
    CcError::new("SKILL_ARCHIVE_INVALID", message)
}

fn zip64_unsupported_error() -> CcError {
    archive_invalid_error("ZIP64 归档元数据不受支持，已拒绝导入")
        .with_recovery("请使用 GitHub codeload 生成的标准 ZIP，或将所需丹方保存为本地文件夹后使用本地导入。")
}

fn archive_entry_limit_error() -> CcError {
    CcError::new(
        "SKILL_FILE_LIMIT",
        format!("GitHub 归档条目数超过 {MAX_ARCHIVE_ENTRIES} 个安全上限，已拒绝导入"),
    )
    .with_recovery("请精简仓库中的非丹方文件后重试，或将所需丹方保存为本地文件夹后使用本地导入。")
}

fn archive_declared_too_large_error() -> CcError {
    CcError::new(
        "SKILL_TOTAL_TOO_LARGE",
        format!(
            "GitHub 归档声明的解压总量超过 {} MiB 安全上限，已拒绝导入",
            MAX_ARCHIVE_UNCOMPRESSED_BYTES / 1024 / 1024
        ),
    )
    .with_recovery("请移除仓库中的大型媒体和构建产物后重试，或将所需丹方保存为本地文件夹后使用本地导入。")
}

fn duplicate_archive_entry_error() -> CcError {
    CcError::new(
        "SKILL_DUPLICATE_ENTRY",
        "GitHub 归档包含重复条目名称，已拒绝导入",
    )
    .with_recovery("请移除重复条目或重复的 SKILL.md 后重试。")
}

fn zip_u16(bytes: &[u8], offset: usize) -> CcResult<u16> {
    let value = bytes
        .get(offset..offset.saturating_add(2))
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(|| archive_invalid_error("GitHub 归档中央目录不完整"))?;
    Ok(u16::from_le_bytes(value))
}

fn zip_u32(bytes: &[u8], offset: usize) -> CcResult<u32> {
    let value = bytes
        .get(offset..offset.saturating_add(4))
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(|| archive_invalid_error("GitHub 归档中央目录不完整"))?;
    Ok(u32::from_le_bytes(value))
}

fn scan_raw_central_directory(
    archive_bytes: &[u8],
    deadline: Option<Instant>,
) -> CcResult<RawArchiveSummary> {
    ensure_import_deadline(deadline)?;
    if archive_bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(archive_too_large_error(MAX_ARCHIVE_BYTES));
    }
    if archive_bytes.len() < 22 {
        return Err(archive_invalid_error("GitHub 归档不是有效的 ZIP"));
    }

    let eocd_signature = [0x50, 0x4b, 0x05, 0x06];
    let search_start = archive_bytes
        .len()
        .saturating_sub(22 + u16::MAX as usize);
    let mut cursor = archive_bytes.len() - 22;
    let mut scanned = 0usize;
    let eocd_offset = loop {
        if scanned % 4096 == 0 {
            ensure_import_deadline(deadline)?;
        }
        if archive_bytes[cursor..cursor + 4] == eocd_signature
            && zip_u16(archive_bytes, cursor + 20)? as usize + 22
                == archive_bytes.len() - cursor
        {
            break cursor;
        }
        if cursor == search_start {
            return Err(archive_invalid_error("GitHub 归档缺少有效的中央目录结尾记录"));
        }
        cursor -= 1;
        scanned += 1;
    };
    ensure_import_deadline(deadline)?;

    let disk_number = zip_u16(archive_bytes, eocd_offset + 4)?;
    let central_disk = zip_u16(archive_bytes, eocd_offset + 6)?;
    let entries_on_disk = zip_u16(archive_bytes, eocd_offset + 8)?;
    let total_entries = zip_u16(archive_bytes, eocd_offset + 10)?;
    let central_size = zip_u32(archive_bytes, eocd_offset + 12)?;
    let central_offset = zip_u32(archive_bytes, eocd_offset + 16)?;
    if disk_number != 0 || central_disk != 0 || entries_on_disk != total_entries {
        return Err(archive_invalid_error("GitHub 归档不支持分卷 ZIP"));
    }
    if total_entries == u16::MAX || total_entries as usize > MAX_ARCHIVE_ENTRIES {
        return Err(archive_entry_limit_error());
    }
    if central_size == u32::MAX || central_offset == u32::MAX {
        return Err(zip64_unsupported_error());
    }

    let central_start = central_offset as usize;
    let central_end = central_start
        .checked_add(central_size as usize)
        .ok_or_else(|| archive_invalid_error("GitHub 归档中央目录偏移溢出"))?;
    if central_start > central_end || central_end != eocd_offset {
        return Err(archive_invalid_error("GitHub 归档中央目录范围无效"));
    }

    let central_signature = [0x50, 0x4b, 0x01, 0x02];
    let mut names = HashSet::with_capacity(total_entries as usize);
    let mut has_duplicate_names = false;
    let mut declared_bytes = 0u64;
    let mut cursor = central_start;
    for _ in 0..total_entries {
        ensure_import_deadline(deadline)?;
        let fixed_end = cursor
            .checked_add(46)
            .filter(|end| *end <= central_end)
            .ok_or_else(|| archive_invalid_error("GitHub 归档中央目录条目被截断"))?;
        if archive_bytes[cursor..cursor + 4] != central_signature {
            return Err(archive_invalid_error("GitHub 归档中央目录条目签名无效"));
        }
        let compressed_bytes = zip_u32(archive_bytes, cursor + 20)?;
        let uncompressed_bytes = zip_u32(archive_bytes, cursor + 24)?;
        let name_length = zip_u16(archive_bytes, cursor + 28)? as usize;
        let extra_length = zip_u16(archive_bytes, cursor + 30)? as usize;
        let comment_length = zip_u16(archive_bytes, cursor + 32)? as usize;
        if compressed_bytes == u32::MAX || uncompressed_bytes == u32::MAX {
            return Err(zip64_unsupported_error());
        }
        let record_end = fixed_end
            .checked_add(name_length)
            .and_then(|end| end.checked_add(extra_length))
            .and_then(|end| end.checked_add(comment_length))
            .filter(|end| *end <= central_end)
            .ok_or_else(|| archive_invalid_error("GitHub 归档中央目录条目越界"))?;
        declared_bytes = declared_bytes.saturating_add(uncompressed_bytes as u64);
        let name_slice = &archive_bytes[fixed_end..fixed_end + name_length];
        if !names.insert(name_slice.to_vec()) {
            has_duplicate_names = true;
        }
        cursor = record_end;
    }
    if cursor != central_end {
        return Err(archive_invalid_error("GitHub 归档中央目录包含未识别的尾随记录"));
    }
    ensure_import_deadline(deadline)?;
    if declared_bytes > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
        return Err(archive_declared_too_large_error());
    }
    if has_duplicate_names {
        return Err(duplicate_archive_entry_error());
    }
    Ok(RawArchiveSummary {
        entries: total_entries as usize,
        declared_bytes,
        has_duplicate_names,
    })
}

fn read_manifest_bounded<R: Read>(
    reader: &mut R,
    deadline: Option<Instant>,
) -> CcResult<Vec<u8>> {
    let mut contents = Vec::with_capacity(MANIFEST_READ_CHUNK_BYTES);
    let mut buffer = [0u8; MANIFEST_READ_CHUNK_BYTES];
    loop {
        ensure_import_deadline(deadline)?;
        let remaining = (MAX_SKILL_FILE_BYTES + 1).saturating_sub(contents.len() as u64) as usize;
        if remaining == 0 {
            break;
        }
        let amount = remaining.min(buffer.len());
        let read = reader
            .read(&mut buffer[..amount])
            .map_err(|error| CcError::io("无法解压 SKILL.md", error))?;
        if read == 0 {
            break;
        }
        contents.extend_from_slice(&buffer[..read]);
        ensure_import_deadline(deadline)?;
    }
    Ok(contents)
}

async fn get_json(client: &Client, url: &str, deadline: Instant) -> CcResult<Value> {
    timeout_at(
        deadline,
        async {
            let response = client
                .get(url)
                .header(USER_AGENT, "CodeCauldron/0.4")
                .header(ACCEPT, HeaderValue::from_static("application/vnd.github+json"))
                .header("X-GitHub-Api-Version", "2022-11-28")
                .send()
                .await
                .map_err(|_| {
                    CcError::new("GITHUB_UNAVAILABLE", "无法连接 GitHub，请检查网络后重试")
                        .retryable()
                })?;
            if !response.status().is_success() {
                return Err(CcError::new(
                    "GITHUB_ACCESS_FAILED",
                    format!("GitHub 返回状态码 {}", response.status().as_u16()),
                ));
            }
            response.json().await.map_err(|_| {
                CcError::new("GITHUB_INVALID_RESPONSE", "GitHub 返回了无法解析的数据")
            })
        },
    )
    .await
    .map_err(|_| import_timeout_error())?
}

async fn get_limited_bytes(
    client: &Client,
    url: &str,
    limit: u64,
    deadline: Instant,
) -> CcResult<Vec<u8>> {
    timeout_at(deadline, get_limited_bytes_inner(client, url, limit))
        .await
        .map_err(|_| import_timeout_error())?
}

async fn get_limited_bytes_inner(
    client: &Client,
    url: &str,
    limit: u64,
) -> CcResult<Vec<u8>> {
    let mut response = client
        .get(url)
        .header(USER_AGENT, "CodeCauldron/0.4")
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() && error.is_connect() {
                CcError::new(
                    "GITHUB_CONNECT_TIMEOUT",
                    format!(
                        "GitHub 下载连接超过 {} 秒连接预算",
                        GITHUB_CONNECT_TIMEOUT.as_secs()
                    ),
                )
                .retryable()
            } else if error.is_timeout() {
                CcError::new(
                    "GITHUB_READ_TIMEOUT",
                    format!(
                        "GitHub 响应头超过 {} 秒读取预算",
                        GITHUB_READ_TIMEOUT.as_secs()
                    ),
                )
                .retryable()
                .with_recovery(format!(
                    "请检查网络后重试；仍在推进的慢下载只受 {} 秒总期限约束。",
                    GITHUB_IMPORT_TIMEOUT.as_secs()
                ))
            } else {
                CcError::new("GITHUB_UNAVAILABLE", "无法下载 GitHub 仓库归档").retryable()
            }
        })?;
    if !response.status().is_success() {
        return Err(CcError::new(
            "GITHUB_ACCESS_FAILED",
            format!("GitHub 归档返回状态码 {}", response.status().as_u16()),
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > limit)
    {
        return Err(archive_too_large_error(limit));
    }
    let mut bytes = Vec::with_capacity(
        response
            .content_length()
            .unwrap_or_default()
            .min(limit) as usize,
    );
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        if error.is_timeout() {
            CcError::new(
                "GITHUB_READ_TIMEOUT",
                format!(
                    "GitHub 归档下载停顿超过 {} 秒",
                    GITHUB_READ_TIMEOUT.as_secs()
                ),
            )
            .retryable()
            .with_recovery(format!(
                "请检查网络后重试；仍在推进的慢下载只受 {} 秒总期限约束。",
                GITHUB_IMPORT_TIMEOUT.as_secs()
            ))
        } else {
            CcError::io("无法读取 GitHub 仓库归档", error).with_recovery("请检查网络后重试。")
        }
    })? {
        if bytes.len() as u64 + chunk.len() as u64 > limit {
            return Err(archive_too_large_error(limit));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
fn extract_manifest_from_zip(
    archive_bytes: &[u8],
    requested_subdirectory: Option<&str>,
    repo: &str,
    commit_sha: &str,
    prefer: Option<&str>,
) -> CcResult<(Vec<u8>, Option<String>)> {
    extract_manifest_from_zip_until(
        archive_bytes,
        requested_subdirectory,
        repo,
        commit_sha,
        prefer,
        None,
        &|| {},
    )
}

fn extract_manifest_from_zip_until(
    archive_bytes: &[u8],
    requested_subdirectory: Option<&str>,
    repo: &str,
    commit_sha: &str,
    prefer: Option<&str>,
    deadline: Option<Instant>,
    on_extract: &dyn Fn(),
) -> CcResult<(Vec<u8>, Option<String>)> {
    ensure_import_deadline(deadline)?;
    let raw_summary = scan_raw_central_directory(archive_bytes, deadline)?;
    ensure_import_deadline(deadline)?;
    let mut archive = ZipArchive::new(Cursor::new(archive_bytes))
        .map_err(|_| CcError::new("SKILL_ARCHIVE_INVALID", "GitHub 归档不是有效的 ZIP"))?;
    ensure_import_deadline(deadline)?;
    if archive.has_duplicate_names() {
        return Err(duplicate_archive_entry_error());
    }
    if archive.len() != raw_summary.entries {
        return Err(archive_invalid_error("GitHub 归档中央目录计数不一致"));
    }
    let requested = requested_subdirectory
        .map(|value| value.trim_matches('/').to_string())
        .filter(|value| !value.is_empty());
    let candidates = preflight_archive(
        &mut archive,
        requested.as_deref(),
        repo,
        commit_sha,
        raw_summary,
        deadline,
    )?;
    if candidates.is_empty() {
        return Err(if requested.is_some() {
            CcError::new(
                "SKILL_MANIFEST_MISSING",
                "指定 GitHub 子目录中缺少 SKILL.md",
            )
        } else {
            CcError::new(
                "SKILL_MANIFEST_MISSING",
                "GitHub 仓库中未找到 SKILL.md",
            )
        });
    }

    on_extract();
    let mut total_read = 0u64;
    let mut root_manifest: Option<Vec<u8>> = None;
    let mut selected_manifest: Option<Vec<u8>> = None;
    let mut nested_manifests = Vec::new();
    for candidate in candidates {
        ensure_import_deadline(deadline)?;
        let mut entry = archive
            .by_index(candidate.index)
            .map_err(|_| CcError::new("SKILL_ARCHIVE_INVALID", "无法读取 ZIP 条目"))?;
        let contents = read_manifest_bounded(&mut entry, deadline)?;
        if contents.len() as u64 > MAX_SKILL_FILE_BYTES {
            return Err(CcError::new(
                "SKILL_FILE_TOO_LARGE",
                format!("解压后的 SKILL.md 超过 {} KiB", MAX_SKILL_FILE_BYTES / 1024),
            )
            .with_recovery("请缩小 SKILL.md，或改用只包含所需丹方的子目录链接。"));
        }
        total_read = total_read.saturating_add(contents.len() as u64);
        if total_read > MAX_SKILL_TOTAL_BYTES {
            return Err(CcError::new(
                "SKILL_TOTAL_TOO_LARGE",
                format!(
                    "丹方归档待读取内容总量超过 {} MiB 安全上限",
                    MAX_SKILL_TOTAL_BYTES / 1024 / 1024
                ),
            )
            .with_recovery("请改用具体丹方目录的 GitHub tree 链接后重试。"));
        }
        if let Some(subdirectory) = &requested {
            if candidate.relative == format!("{subdirectory}/SKILL.md") {
                selected_manifest = Some(contents);
            }
        } else if candidate.relative == "SKILL.md" {
            root_manifest = Some(contents);
        } else {
            nested_manifests.push((candidate.relative, contents));
        }
        ensure_import_deadline(deadline)?;
    }

    if let Some(manifest) = selected_manifest {
        return Ok((manifest, requested));
    }
    if requested.is_some() {
        return Err(CcError::new(
            "SKILL_MANIFEST_MISSING",
            "指定 GitHub 子目录中缺少 SKILL.md",
        ));
    }
    if let Some(manifest) = root_manifest {
        return Ok((manifest, None));
    }
    if nested_manifests.is_empty() {
        return Err(CcError::new(
            "SKILL_MANIFEST_MISSING",
            "GitHub 仓库中未找到 SKILL.md",
        ));
    }
    let terms: Vec<String> = prefer
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .filter(|term| term.chars().count() >= 2)
        .collect();
    let mut best: Option<(i32, usize, String, Vec<u8>)> = None;
    for (relative, contents) in nested_manifests {
        ensure_import_deadline(deadline)?;
        let depth = relative.matches('/').count();
        let path_lower = relative.to_ascii_lowercase();
        let text_lower = String::from_utf8_lossy(&contents).to_ascii_lowercase();
        let mut score = 0i32;
        for term in &terms {
            if path_lower.contains(term.as_str()) {
                score += 4;
            }
            if text_lower.contains(term.as_str()) {
                score += 1;
            }
        }
        let better = match &best {
            None => true,
            Some((best_score, best_depth, best_path, _)) => {
                score > *best_score
                    || (score == *best_score
                        && (depth < *best_depth
                            || (depth == *best_depth && relative < *best_path)))
            }
        };
        if better {
            best = Some((score, depth, relative, contents));
        }
    }
    let (_, _, relative, contents) = best.expect("nested manifests are not empty");
    let directory = relative
        .strip_suffix("/SKILL.md")
        .unwrap_or_default()
        .to_string();
    Ok((
        contents,
        if directory.is_empty() {
            None
        } else {
            Some(directory)
        },
    ))
}

fn preflight_archive(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    requested: Option<&str>,
    repo: &str,
    commit_sha: &str,
    raw_summary: RawArchiveSummary,
    deadline: Option<Instant>,
) -> CcResult<Vec<ManifestCandidate>> {
    if raw_summary.has_duplicate_names || archive.has_duplicate_names() {
        return Err(duplicate_archive_entry_error());
    }
    if raw_summary.entries > MAX_ARCHIVE_ENTRIES || archive.len() != raw_summary.entries {
        return Err(archive_entry_limit_error());
    }
    let expected_prefix = format!("{repo}-{commit_sha}");
    let mut candidates = Vec::new();
    let mut archive_declared_bytes = 0u64;
    let mut manifest_declared_bytes = 0u64;
    let mut normalized_paths = HashSet::with_capacity(raw_summary.entries);

    for index in 0..archive.len() {
        ensure_import_deadline(deadline)?;
        let entry = archive
            .by_index(index)
            .map_err(|_| CcError::new("SKILL_ARCHIVE_INVALID", "无法读取 ZIP 条目"))?;
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(CcError::new(
                "SKILL_PATH_TRAVERSAL",
                "ZIP 条目包含绝对路径或上级目录，已拒绝导入",
            ));
        };
        let name = entry
            .name()
            .map_err(|_| CcError::new("SKILL_ARCHIVE_INVALID", "ZIP 条目名称无效"))?
            .replace('\\', "/");
        if name.split('/').any(|part| part == ".." || part.contains(':')) {
            return Err(CcError::new(
                "SKILL_PATH_TRAVERSAL",
                "ZIP 条目路径无效，已拒绝导入",
            ));
        }
        let normalized = enclosed.to_string_lossy().replace('\\', "/");
        if normalized.is_empty() {
            return Err(archive_invalid_error("ZIP 条目名称不能为空"));
        }
        let normalized_key = normalized.trim_end_matches('/').to_ascii_lowercase();
        if !normalized_paths.insert(normalized_key) {
            return Err(duplicate_archive_entry_error());
        }
        archive_declared_bytes = archive_declared_bytes.saturating_add(entry.size());
        if archive_declared_bytes > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
            return Err(CcError::new(
                "SKILL_TOTAL_TOO_LARGE",
                format!(
                    "GitHub 归档声明的解压总量超过 {} MiB 安全上限，已拒绝导入",
                    MAX_ARCHIVE_UNCOMPRESSED_BYTES / 1024 / 1024
                ),
            )
            .with_recovery("请改用只包含具体丹方目录的 GitHub tree 链接后重试。"));
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(CcError::new(
                "SKILL_SYMLINK_REJECTED",
                "丹方归档包含符号链接，已拒绝导入",
            ));
        }
        if entry.is_dir() {
            continue;
        }

        let relative = archive_relative_path(&normalized, &expected_prefix);
        let is_relevant_manifest = match requested {
            Some(directory) => relative == format!("{directory}/SKILL.md"),
            None => relative == "SKILL.md" || relative.ends_with("/SKILL.md"),
        };
        if !is_relevant_manifest {
            continue;
        }
        if candidates.len() >= MAX_SKILL_FILES {
            return Err(CcError::new(
                "SKILL_FILE_LIMIT",
                format!(
                    "丹方归档中待读取的丹方文件超过 {MAX_SKILL_FILES} 个安全上限，已拒绝导入"
                ),
            )
            .with_recovery("请改用只包含一个丹方目录的 GitHub tree 链接后重试。"));
        }
        let declared = entry.size();
        if declared > MAX_SKILL_FILE_BYTES {
            return Err(CcError::new(
                "SKILL_FILE_TOO_LARGE",
                format!(
                    "ZIP 内单个待读取文件声明超过 {} KiB 安全上限，已拒绝导入",
                    MAX_SKILL_FILE_BYTES / 1024
                ),
            )
            .with_recovery("请缩小 SKILL.md，或改用只包含所需丹方的子目录链接。"));
        }
        manifest_declared_bytes = manifest_declared_bytes.saturating_add(declared);
        if manifest_declared_bytes > MAX_SKILL_TOTAL_BYTES {
            return Err(CcError::new(
                "SKILL_TOTAL_TOO_LARGE",
                format!(
                    "丹方归档待读取内容声明总量超过 {} MiB 安全上限，已拒绝导入",
                    MAX_SKILL_TOTAL_BYTES / 1024 / 1024
                ),
            )
            .with_recovery("请改用具体丹方目录的 GitHub tree 链接后重试。"));
        }
        candidates.push(ManifestCandidate {
            index,
            relative,
        });
    }
    if archive_declared_bytes != raw_summary.declared_bytes {
        return Err(archive_invalid_error("GitHub 归档中央目录声明总量不一致"));
    }
    Ok(candidates)
}

fn archive_relative_path(normalized: &str, expected_prefix: &str) -> String {
    if normalized == expected_prefix {
        String::new()
    } else if let Some(rest) = normalized.strip_prefix(&format!("{expected_prefix}/")) {
        rest.to_string()
    } else {
        let mut parts = normalized.splitn(2, '/');
        parts.next();
        parts.next().unwrap_or_default().to_string()
    }
}

fn is_hex_commit(value: &str) -> bool {
    value.len() == 40 && value.chars().all(|character| character.is_ascii_hexdigit())
}

fn sanitize_id_component(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn truncate_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::io::Write;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio::task::JoinHandle;
    use tokio::time::sleep;
    use zip::CompressionMethod;
    use zip::write::{SimpleFileOptions, ZipWriter};

    const TEST_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn valid_manifest() -> Vec<u8> {
        b"---\nname: Import fixture\ndescription: Synthetic archive test\n---\n\nFollow the fixture.\n"
            .to_vec()
    }

    fn build_zip(
        write_entries: impl FnOnce(&mut ZipWriter<&mut Cursor<Vec<u8>>>),
    ) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);
            write_entries(&mut writer);
            writer.finish().expect("finish zip");
        }
        cursor.into_inner()
    }

    fn synthetic_archive(target_size: usize) -> Vec<u8> {
        fn build_with_filler(filler_len: usize) -> Vec<u8> {
            build_zip(|writer| {
                writer
                    .start_file("repo-sha/SKILL.md", SimpleFileOptions::default())
                    .expect("start manifest");
                writer.write_all(&valid_manifest()).expect("write manifest");
                writer
                    .start_file(
                        "repo-sha/assets/padding.bin",
                        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                    )
                    .expect("start filler");
                let chunk = [0u8; 64 * 1024];
                let mut remaining = filler_len;
                while remaining > 0 {
                    let amount = remaining.min(chunk.len());
                    writer.write_all(&chunk[..amount]).expect("write filler");
                    remaining -= amount;
                }
            })
        }

        let base = build_with_filler(0);
        assert!(target_size >= base.len());
        let archive = build_with_filler(target_size - base.len());
        assert_eq!(archive.len(), target_size);
        archive
    }

    fn archive_with_total_entries(total_entries: usize) -> Vec<u8> {
        assert!(total_entries >= 1);
        build_zip(|writer| {
            writer
                .start_file(
                    "repo-sha/SKILL.md",
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                )
                .expect("start manifest");
            writer.write_all(&valid_manifest()).expect("write manifest");
            for index in 1..total_entries {
                writer
                    .start_file(
                        format!("repo-sha/assets/{index}.bin"),
                        SimpleFileOptions::default()
                            .compression_method(CompressionMethod::Stored),
                    )
                    .expect("start filler entry");
            }
        })
    }

    fn test_client() -> Client {
        github_client().expect("test client")
    }

    struct SlowManifestReader {
        bytes_read: usize,
        delay: Duration,
    }

    impl Read for SlowManifestReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(self.delay);
            let amount = buffer.len().min(4096);
            buffer[..amount].fill(b'x');
            self.bytes_read += amount;
            Ok(amount)
        }
    }

    fn replace_central_entry_name(
        archive: &mut [u8],
        target_index: usize,
        replacement: &[u8],
    ) {
        let eocd = archive
            .windows(4)
            .rposition(|window| window == b"PK\x05\x06")
            .expect("end of central directory");
        let mut cursor =
            u32::from_le_bytes(archive[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
        let mut index = 0usize;
        loop {
            assert_eq!(&archive[cursor..cursor + 4], b"PK\x01\x02");
            let name_length = u16::from_le_bytes(archive[cursor + 28..cursor + 30].try_into().unwrap())
                as usize;
            let extra_length = u16::from_le_bytes(archive[cursor + 30..cursor + 32].try_into().unwrap())
                as usize;
            let comment_length =
                u16::from_le_bytes(archive[cursor + 32..cursor + 34].try_into().unwrap()) as usize;
            let name_start = cursor + 46;
            if index == target_index {
                assert_eq!(name_length, replacement.len());
                archive[name_start..name_start + name_length].copy_from_slice(replacement);
                return;
            }
            cursor = name_start + name_length + extra_length + comment_length;
            index += 1;
        }
    }

    struct TestServer {
        url: String,
        task: JoinHandle<()>,
    }

    async fn spawn_server<F, Fut>(handler: F) -> TestServer
    where
        F: FnOnce(TcpStream) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bind test server");
        let address = listener.local_addr().expect("test server address");
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept request");
            let mut request = [0u8; 4096];
            let _ = stream.read(&mut request).await.expect("read request");
            handler(stream).await;
        });
        TestServer {
            url: format!("http://{address}/archive.zip"),
            task,
        }
    }

    async fn serve_content_length(archive: Vec<u8>) -> TestServer {
        spawn_server(move |mut stream| async move {
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                archive.len()
            );
            stream
                .write_all(headers.as_bytes())
                .await
                .expect("write headers");
            stream.write_all(&archive).await.expect("write archive");
            stream.shutdown().await.expect("shutdown response");
        })
        .await
    }

    async fn serve_chunked(archive: Vec<u8>) -> TestServer {
        spawn_server(move |mut stream| async move {
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                )
                .await
                .expect("write headers");
            for chunk in archive.chunks(64 * 1024) {
                let header = format!("{:X}\r\n", chunk.len());
                stream
                    .write_all(header.as_bytes())
                    .await
                    .expect("write chunk size");
                stream.write_all(chunk).await.expect("write chunk body");
                stream.write_all(b"\r\n").await.expect("write chunk end");
            }
            stream
                .write_all(b"0\r\n\r\n")
                .await
                .expect("write chunked end");
            stream.shutdown().await.expect("shutdown response");
        })
        .await
    }

    fn extract_fixture(archive: &[u8]) -> CcResult<(Vec<u8>, Option<String>)> {
        extract_manifest_from_zip(archive, None, "repo", TEST_SHA, None)
    }

    #[test]
    fn parses_frontmatter_lists_and_multiline_description() {
        let markdown = br#"---
name: Login polish
description: >
  Improve hierarchy and contrast
  without changing behavior
triggers:
  - login
  - beautify
scenarios: [frontend, visual]
license: MIT
version: 1.2.0
---

Follow the repository rules and verify with screenshots.
"#;
        let parsed = parse_skill_markdown(markdown).expect("parse");
        assert_eq!(parsed.name, "Login polish");
        assert_eq!(
            parsed.description,
            "Improve hierarchy and contrast without changing behavior"
        );
        assert_eq!(parsed.triggers, vec!["beautify", "login"]);
        assert_eq!(parsed.scenarios, vec!["frontend", "visual"]);
        assert_eq!(parsed.license.as_deref(), Some("MIT"));
        assert_eq!(parsed.version, "1.2.0");
    }

    #[test]
    fn ignores_unknown_nested_frontmatter_fields() {
        let markdown = br#"---
name: Nested hook fixture
description: Parse the portable manifest fields only.
hooks:
  Stop:
    - hooks:
        - type: command
          command: "never executed by the importer"
          timeout: 600
---

Read this fixture without executing hooks.
"#;
        let parsed = parse_skill_markdown(markdown).expect("unknown nested fields are metadata");
        assert_eq!(parsed.name, "Nested hook fixture");
        assert_eq!(
            parsed.description,
            "Parse the portable manifest fields only."
        );
        assert_eq!(parsed.triggers, vec!["nested hook fixture"]);
        assert!(parsed.instruction.contains("without executing hooks"));
    }

    #[test]
    fn parses_repository_and_tree_urls() {
        let base = parse_github_url("https://github.com/owner/repo.git", None).expect("base");
        assert_eq!(base.owner, "owner");
        assert_eq!(base.repo, "repo");
        assert!(base.revision.is_none());

        let tree = parse_github_url(
            "https://github.com/owner/repo/tree/v1.2.0/skills/login",
            None,
        )
        .expect("tree");
        assert_eq!(tree.revision.as_deref(), Some("v1.2.0"));
        assert_eq!(tree.subdirectory.as_deref(), Some("skills/login"));

        let pinned = parse_github_url(
            "https://github.com/owner/repo/tree/main/skills/login",
            Some("0123456789abcdef0123456789abcdef01234567"),
        )
        .expect("pinned tree");
        assert_eq!(
            pinned.revision.as_deref(),
            Some("0123456789abcdef0123456789abcdef01234567")
        );
        assert_eq!(pinned.subdirectory.as_deref(), Some("skills/login"));

        assert!(parse_github_url("http://github.com/owner/repo", None).is_err());
        assert!(parse_github_url("https://github.com/owner/repo?token=x", None).is_err());
        assert_eq!(
            github_repo_key("https://github.com/Owner/Repo.git").expect("repo key"),
            "owner/repo"
        );
        assert_eq!(
            github_repo_key("https://github.com/owner/repo/tree/main/skills/login")
                .expect("tree repo key"),
            "owner/repo"
        );
    }

    #[test]
    fn rejects_zip_path_traversal() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("repo-sha/../SKILL.md", options)
                .expect("start");
            writer.write_all(b"bad").expect("write");
            writer.finish().expect("finish");
        }
        let bytes = cursor.into_inner();
        let result = extract_manifest_from_zip(
            &bytes,
            None,
            "repo",
            "0123456789abcdef0123456789abcdef01234567",
            None,
        );
        assert!(result.is_err());
    }

    #[test]
    fn imports_local_skill_and_rejects_missing_manifest() {
        let directory = tempfile::tempdir().expect("tempdir");
        fs::write(
            directory.path().join("SKILL.md"),
            "---\nname: Test skill\ndescription: Local fixture\n---\n\nCheck behavior with a test.\n",
        )
        .expect("write");
        let record = import_local_folder(&directory.path().to_string_lossy()).expect("import");
        assert_eq!(record.name, "Test skill");
        assert!(record.id.starts_with("local-"));
        assert!(!record.builtin);

        let empty = tempfile::tempdir().expect("tempdir");
        assert!(import_local_folder(&empty.path().to_string_lossy()).is_err());
    }

    #[test]
    fn local_import_requires_regular_manifest_with_limits() {
        let directory = tempfile::tempdir().expect("tempdir");
        let manifest = directory.path().join("SKILL.md");
        fs::write(&manifest, vec![b'a'; MAX_SKILL_FILE_BYTES as usize + 1]).expect("write");
        assert!(import_local_folder(&directory.path().to_string_lossy()).is_err());
    }

    #[test]
    fn picks_the_nested_manifest_that_matches_the_marketplace_intent() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("repo-sha/skills/pdf/SKILL.md", options)
                .expect("start pdf");
            writer
                .write_all(b"---\nname: PDF\ndescription: Work with PDF documents\n---\n\nRead PDFs.\n")
                .expect("write pdf");
            writer
                .start_file("repo-sha/skills/api-review/SKILL.md", options)
                .expect("start api");
            writer
                .write_all(b"---\nname: API Review\ndescription: Review API endpoints\n---\n\nReview APIs.\n")
                .expect("write api");
            writer.finish().expect("finish");
        }
        let bytes = cursor.into_inner();
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let (manifest, directory) = extract_manifest_from_zip(
            &bytes,
            None,
            "repo",
            sha,
            Some("api code review"),
        )
        .expect("nested manifest is chosen");
        assert_eq!(directory.as_deref(), Some("skills/api-review"));
        let text = String::from_utf8(manifest).expect("utf8");
        assert!(text.contains("API Review"));

        let (manifest, directory) =
            extract_manifest_from_zip(&bytes, None, "repo", sha, Some("pdf documents"))
                .expect("pdf intent");
        assert_eq!(directory.as_deref(), Some("skills/pdf"));
        assert!(String::from_utf8(manifest).expect("utf8").contains("PDF"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn accepts_archive_just_below_20_mib() {
        let archive_len = 20 * 1024 * 1024 - 1;
        let archive = synthetic_archive(archive_len);
        let server = serve_content_length(archive).await;
        let downloaded = get_limited_bytes(
            &test_client(),
            &server.url,
            MAX_ARCHIVE_BYTES,
            Instant::now() + Duration::from_secs(10),
        )
        .await
        .expect("archive just below 20 MiB");
        server.task.await.expect("server task");
        assert_eq!(downloaded.len(), archive_len);
        extract_fixture(&downloaded).expect("extract manifest");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn accepts_exact_20_mib_content_length_archive_with_unrelated_asset() {
        let archive_len = 20 * 1024 * 1024;
        let archive = synthetic_archive(archive_len);
        let server = serve_content_length(archive).await;
        let downloaded = get_limited_bytes(
            &test_client(),
            &server.url,
            MAX_ARCHIVE_BYTES,
            Instant::now() + Duration::from_secs(10),
        )
        .await
        .expect("exact 20 MiB archive");
        server.task.await.expect("server task");
        assert_eq!(downloaded.len(), archive_len);

        let (manifest, directory) = extract_fixture(&downloaded).expect("extract manifest");
        assert!(String::from_utf8(manifest).expect("utf8").contains("Import fixture"));
        assert_eq!(directory, None);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn accepts_20_mib_plus_one_chunked_archive_without_content_length() {
        let archive_len = 20 * 1024 * 1024 + 1;
        let archive = synthetic_archive(archive_len);
        let server = serve_chunked(archive).await;
        let downloaded = get_limited_bytes(
            &test_client(),
            &server.url,
            MAX_ARCHIVE_BYTES,
            Instant::now() + Duration::from_secs(10),
        )
        .await
        .expect("20 MiB + 1 chunked archive");
        server.task.await.expect("server task");
        assert_eq!(downloaded.len(), archive_len);
        extract_fixture(&downloaded).expect("extract chunked archive");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn accepts_exact_64_mib_archive_boundary() {
        let archive_len = 64 * 1024 * 1024;
        let archive = synthetic_archive(archive_len);
        let server = serve_content_length(archive).await;
        let downloaded = get_limited_bytes(
            &test_client(),
            &server.url,
            MAX_ARCHIVE_BYTES,
            Instant::now() + Duration::from_secs(30),
        )
        .await
        .expect("exact 64 MiB archive");
        server.task.await.expect("server task");
        assert_eq!(downloaded.len(), archive_len);
        extract_fixture(&downloaded).expect("extract 64 MiB archive");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn accepts_exact_128_mib_archive_at_configured_limit() {
        assert_eq!(MAX_ARCHIVE_BYTES, 128 * 1024 * 1024);
        let archive_len = MAX_ARCHIVE_BYTES as usize;
        let archive = synthetic_archive(archive_len);
        let server = serve_content_length(archive).await;
        let downloaded = get_limited_bytes(
            &test_client(),
            &server.url,
            MAX_ARCHIVE_BYTES,
            Instant::now() + Duration::from_secs(60),
        )
        .await
        .expect("exact 128 MiB archive");
        server.task.await.expect("server task");
        assert_eq!(downloaded.len(), archive_len);
        extract_fixture(&downloaded).expect("extract 128 MiB archive");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rejects_archive_over_new_cap_from_content_length_before_body() {
        let server = spawn_server(|mut stream| async move {
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                MAX_ARCHIVE_BYTES + 1
            );
            stream
                .write_all(headers.as_bytes())
                .await
                .expect("write headers");
            stream.flush().await.expect("flush headers");
            sleep(Duration::from_millis(150)).await;
        })
        .await;
        let error = get_limited_bytes(
            &test_client(),
            &server.url,
            MAX_ARCHIVE_BYTES,
            Instant::now() + Duration::from_secs(5),
        )
        .await
        .expect_err("archive over cap must fail");
        server.task.await.expect("server task");
        assert_eq!(error.code, "GITHUB_ARCHIVE_TOO_LARGE");
        assert!(error.message.contains("128 MiB"));
        assert!(
            error
                .recovery
                .as_deref()
                .is_some_and(|text| text.contains("本地导入"))
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rejects_archive_over_new_cap_from_chunked_body() {
        let server = spawn_server(|mut stream| async move {
            let _ = stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                )
                .await;
            let chunk = vec![0u8; 64 * 1024];
            let chunk_size = format!("{:X}\r\n", chunk.len());
            let chunks = (MAX_ARCHIVE_BYTES / chunk.len() as u64) as usize;
            for _ in 0..chunks {
                if stream.write_all(chunk_size.as_bytes()).await.is_err()
                    || stream.write_all(&chunk).await.is_err()
                    || stream.write_all(b"\r\n").await.is_err()
                {
                    return;
                }
            }
            let _ = stream.write_all(b"1\r\nX\r\n").await;
        })
        .await;
        let error = get_limited_bytes(
            &test_client(),
            &server.url,
            MAX_ARCHIVE_BYTES,
            Instant::now() + Duration::from_secs(60),
        )
        .await
        .expect_err("chunked archive over cap must fail");
        server.task.abort();
        assert_eq!(error.code, "GITHUB_ARCHIVE_TOO_LARGE");
        assert!(error.message.contains("128 MiB"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn total_deadline_stops_a_slow_stream_across_multiple_reads() {
        let server = spawn_server(|mut stream| async move {
            let _ = stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 64\r\nConnection: close\r\n\r\n",
                )
                .await;
            for _ in 0..64 {
                sleep(Duration::from_millis(35)).await;
                if stream.write_all(b"x").await.is_err() {
                    return;
                }
                let _ = stream.flush().await;
            }
        })
        .await;
        let started = Instant::now();
        let error = get_limited_bytes(
            &test_client(),
            &server.url,
            1024,
            Instant::now() + Duration::from_millis(250),
        )
        .await
        .expect_err("slow stream must hit total deadline");
        let elapsed = started.elapsed();
        server.task.abort();
        assert_eq!(error.code, "SKILL_IMPORT_TIMEOUT");
        assert!(elapsed < Duration::from_millis(1200), "elapsed: {elapsed:?}");
    }

    #[test]
    fn configured_180_second_deadline_expires_at_exact_boundary() {
        assert_eq!(GITHUB_IMPORT_TIMEOUT, Duration::from_secs(180));
        assert_eq!(GITHUB_READ_TIMEOUT, Duration::from_secs(20));
        let started = Instant::now();
        let deadline = started + GITHUB_IMPORT_TIMEOUT;
        ensure_import_deadline_at(Some(deadline), started + Duration::from_secs(179))
            .expect("179 seconds remains inside budget");
        let error = ensure_import_deadline_at(Some(deadline), started + Duration::from_secs(180))
            .expect_err("180-second boundary");
        assert_eq!(error.code, "SKILL_IMPORT_TIMEOUT");
        assert!(error.message.contains("180 秒"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn advancing_slow_response_for_26_seconds_is_not_cut_by_stall_timeout() {
        const BODY_BYTES: usize = 13;
        let server = spawn_server(|mut stream| async move {
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {BODY_BYTES}\r\nConnection: close\r\n\r\n"
            );
            stream
                .write_all(headers.as_bytes())
                .await
                .expect("write headers");
            for _ in 0..BODY_BYTES {
                sleep(Duration::from_secs(2)).await;
                if stream.write_all(b"x").await.is_err() {
                    return;
                }
                let _ = stream.flush().await;
            }
        })
        .await;
        let started = Instant::now();
        let downloaded = get_limited_bytes(
            &test_client(),
            &server.url,
            1024,
            started + Duration::from_secs(35),
        )
        .await
        .expect("an advancing slow response must finish before the total deadline");
        let elapsed = started.elapsed();
        server.task.await.expect("server task");

        assert_eq!(downloaded.len(), BODY_BYTES);
        assert!(
            elapsed >= Duration::from_secs(26),
            "fixture must advance for more than 26 seconds: {elapsed:?}"
        );
        assert!(elapsed < Duration::from_secs(35), "elapsed: {elapsed:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stalled_response_body_trips_20_second_stall_bound() {
        let server = spawn_server(|mut stream| async move {
            if stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nx",
                )
                .await
                .is_err()
            {
                return;
            }
            let _ = stream.flush().await;
            sleep(Duration::from_secs(25)).await;
        })
        .await;
        let started = Instant::now();
        let error = get_limited_bytes(
            &test_client(),
            &server.url,
            1024,
            started + Duration::from_secs(35),
        )
        .await
        .expect_err("stalled body must hit the 20-second stall bound");
        let elapsed = started.elapsed();
        server.task.abort();
        assert_eq!(error.code, "GITHUB_READ_TIMEOUT");
        assert!(elapsed >= Duration::from_secs(19), "elapsed: {elapsed:?}");
        assert!(elapsed < Duration::from_secs(26), "elapsed: {elapsed:?}");
    }

    #[test]
    fn cooperative_deadline_is_checked_between_manifest_read_chunks() {
        let mut reader = SlowManifestReader {
            bytes_read: 0,
            delay: Duration::from_millis(70),
        };
        let started = Instant::now();
        let error = read_manifest_bounded(
            &mut reader,
            Some(started + Duration::from_millis(120)),
        )
        .expect_err("a slow manifest reader must stop at the next chunk boundary");

        assert_eq!(error.code, "SKILL_IMPORT_TIMEOUT");
        assert_eq!(reader.bytes_read, 8192);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn rejects_symlinked_entry_even_when_other_entries_are_valid() {
        let bytes = build_zip(|writer| {
            writer
                .start_file("repo-sha/SKILL.md", SimpleFileOptions::default())
                .expect("start manifest");
            writer.write_all(&valid_manifest()).expect("write manifest");
            writer
                .add_symlink(
                    "repo-sha/assets/link.txt",
                    "../SKILL.md",
                    SimpleFileOptions::default(),
                )
                .expect("add symlink");
        });
        let error = extract_fixture(&bytes).expect_err("symlink must fail");
        assert_eq!(error.code, "SKILL_SYMLINK_REJECTED");
    }

    #[test]
    fn rejects_more_than_200_manifest_candidates() {
        let bytes = build_zip(|writer| {
            for index in 0..=MAX_SKILL_FILES {
                let name = format!("repo-sha/skills/{index}/SKILL.md");
                writer
                    .start_file(
                        name,
                        SimpleFileOptions::default()
                            .compression_method(CompressionMethod::Stored),
                    )
                    .expect("start manifest");
                writer.write_all(&valid_manifest()).expect("write manifest");
            }
        });
        let error = extract_fixture(&bytes).expect_err("201 manifests must fail");
        assert_eq!(error.code, "SKILL_FILE_LIMIT");
        assert!(error.message.contains("200"));
    }

    #[test]
    fn accepts_4096_and_8192_raw_central_directory_entries() {
        assert_eq!(MAX_ARCHIVE_ENTRIES, 8_192);
        for total_entries in [4_096usize, 8_192usize] {
            let bytes = archive_with_total_entries(total_entries);
            let summary = scan_raw_central_directory(&bytes, None).expect("raw scan");
            assert_eq!(summary.entries, total_entries);
            let (manifest, directory) =
                extract_fixture(&bytes).expect("entries at and below cap must import");
            assert_eq!(directory, None);
            assert!(String::from_utf8(manifest).expect("utf8").contains("Import fixture"));
        }
    }

    #[test]
    fn rejects_central_directory_over_new_entry_cap() {
        let bytes = build_zip(|writer| {
            for index in 0..=MAX_ARCHIVE_ENTRIES {
                let name = format!("repo-sha/files/{index}.txt");
                writer
                    .start_file(
                        name,
                        SimpleFileOptions::default()
                            .compression_method(CompressionMethod::Stored),
                    )
                    .expect("start entry");
            }
        });
        let error = extract_fixture(&bytes).expect_err("entry over cap must fail");
        assert_eq!(error.code, "SKILL_FILE_LIMIT");
        assert!(error.message.contains("8192"));
    }

    #[test]
    fn rejects_exact_duplicate_central_directory_name_even_when_zip_crate_deduplicates_len() {
        let mut bytes = build_zip(|writer| {
            writer
                .start_file("repo-sha/SKILL.md", SimpleFileOptions::default())
                .expect("start manifest");
            writer.write_all(&valid_manifest()).expect("write manifest");
            writer
                .start_file("repo-sha/skill.md", SimpleFileOptions::default())
                .expect("start case variant");
            writer.write_all(&valid_manifest()).expect("write case variant");
        });
        replace_central_entry_name(&mut bytes, 1, b"repo-sha/SKILL.md");

        let error = extract_fixture(&bytes).expect_err("duplicate raw entry must fail");
        assert_eq!(error.code, "SKILL_DUPLICATE_ENTRY");
    }

    #[test]
    fn rejects_case_folded_duplicate_entry_paths() {
        let bytes = build_zip(|writer| {
            writer
                .start_file("repo-sha/SKILL.md", SimpleFileOptions::default())
                .expect("start manifest");
            writer.write_all(&valid_manifest()).expect("write manifest");
            writer
                .start_file("repo-sha/skill.md", SimpleFileOptions::default())
                .expect("start case variant");
            writer.write_all(&valid_manifest()).expect("write case variant");
        });

        let error = extract_fixture(&bytes).expect_err("case-folded duplicate must fail");
        assert_eq!(error.code, "SKILL_DUPLICATE_ENTRY");
    }

    #[test]
    fn rejects_oversized_manifest_declaration() {
        let oversized = vec![b'a'; MAX_SKILL_FILE_BYTES as usize + 1];
        let bytes = build_zip(|writer| {
            writer
                .start_file(
                    "repo-sha/SKILL.md",
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                )
                .expect("start manifest");
            writer.write_all(&oversized).expect("write manifest");
        });
        let error = extract_fixture(&bytes).expect_err("oversized manifest must fail");
        assert_eq!(error.code, "SKILL_FILE_TOO_LARGE");
        assert!(error.message.contains("256 KiB"));
    }

    #[test]
    fn rejects_manifest_declared_total_over_5_mib() {
        let bytes = build_zip(|writer| {
            let payload = vec![b'a'; MAX_SKILL_FILE_BYTES as usize];
            for index in 0..=MAX_SKILL_TOTAL_BYTES / MAX_SKILL_FILE_BYTES {
                let name = format!("repo-sha/skills/{index}/SKILL.md");
                writer
                    .start_file(name, SimpleFileOptions::default())
                    .expect("start manifest");
                writer.write_all(&payload).expect("write manifest");
            }
        });
        let error = extract_fixture(&bytes).expect_err("manifest total must fail");
        assert_eq!(error.code, "SKILL_TOTAL_TOO_LARGE");
        assert!(error.message.contains("5 MiB"));
    }

    #[test]
    fn rejects_global_declared_uncompressed_total_over_160_mib() {
        let mut bytes = build_zip(|writer| {
            writer
                .start_file(
                    "repo-sha/SKILL.md",
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                )
                .expect("start manifest");
            writer.write_all(&valid_manifest()).expect("write manifest");
            writer
                .start_file(
                    "repo-sha/assets/padding.bin",
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                )
                .expect("start padding");
            writer.write_all(b"small fixture").expect("write padding");
        });
        let declared = (MAX_ARCHIVE_UNCOMPRESSED_BYTES + 1) as u32;
        let local = bytes
            .windows(4)
            .position(|window| window == b"PK\x03\x04")
            .expect("local header");
        let central = bytes
            .windows(4)
            .position(|window| window == b"PK\x01\x02")
            .expect("central header");
        bytes[local + 22..local + 26].copy_from_slice(&declared.to_le_bytes());
        bytes[central + 24..central + 28].copy_from_slice(&declared.to_le_bytes());
        let error = extract_fixture(&bytes).expect_err("global declared total must fail");
        assert_eq!(error.code, "SKILL_TOTAL_TOO_LARGE");
        assert!(error.message.contains("160 MiB"));
    }

    #[test]
    #[ignore = "requires CODECAULDRON_REAL_ARCHIVE_FIXTURE from the local taste-skill audit"]
    fn real_archive_snapshot_extracts_and_persists_all_manifests() {
        const COMMIT: &str = "033b4aa63209158a6a8dd90c8a20bc2e782efbca";
        const ARCHIVE_BYTES: usize = 104_791_512;
        const RAW_ENTRIES: usize = 4_115;
        const DECLARED_BYTES: u64 = 125_529_392;
        const MANIFEST_COUNT: usize = 17;
        const MANIFEST_BYTES: u64 = 40_531;
        const ARCHIVE_SHA256: &str =
            "a9e804492a239001b3d642a346dc6e7f554cdf10052b68d05484d830f23869dc";

        let fixture_path = std::env::var_os("CODECAULDRON_REAL_ARCHIVE_FIXTURE")
            .expect("set CODECAULDRON_REAL_ARCHIVE_FIXTURE to the local audit ZIP");
        let bytes = fs::read(&fixture_path).expect("read local audit ZIP");
        assert_eq!(bytes.len(), ARCHIVE_BYTES);
        assert_eq!(sha256_hex(&bytes), ARCHIVE_SHA256);

        let deadline = Instant::now() + GITHUB_IMPORT_TIMEOUT;
        let raw_summary =
            scan_raw_central_directory(&bytes, Some(deadline)).expect("scan audit ZIP");
        assert_eq!(raw_summary.entries, RAW_ENTRIES);
        assert_eq!(raw_summary.declared_bytes, DECLARED_BYTES);
        assert!(!raw_summary.has_duplicate_names);

        let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice())).expect("open audit ZIP");
        assert_eq!(archive.len(), RAW_ENTRIES);
        let candidates = preflight_archive(
            &mut archive,
            None,
            "taste-skill",
            COMMIT,
            raw_summary,
            Some(deadline),
        )
        .expect("preflight audit ZIP");
        assert_eq!(candidates.len(), MANIFEST_COUNT);
        let (default_manifest, default_directory) =
            extract_manifest_from_zip(&bytes, None, "taste-skill", COMMIT, None)
                .expect("default repository import selects a manifest");
        assert_eq!(default_directory.as_deref(), Some("skills/taste-copywriting"));
        let default_parsed =
            parse_skill_markdown(&default_manifest).expect("default selection is importable");
        assert_eq!(default_parsed.name, "taste-copywriting");

        let mut temporary = None;
        let store_root = if let Some(path) =
            std::env::var_os("CODECAULDRON_REAL_ARCHIVE_STORE").map(std::path::PathBuf::from)
        {
            fs::create_dir_all(&path).expect("create disposable audit store");
            path
        } else {
            let directory = tempfile::tempdir().expect("temporary audit store");
            let path = directory.path().to_path_buf();
            temporary = Some(directory);
            path
        };
        let database = cc_core::store::Database::open(store_root.join("audit.sqlite3"))
            .expect("open disposable SQLite store");
        let manifest_root = store_root.join("manifests");
        let mut total_manifest_bytes = 0u64;
        let mut relative_paths = Vec::new();
        let mut content_hashes = HashSet::new();

        for candidate in &candidates {
            let subdirectory = candidate
                .relative
                .strip_suffix("/SKILL.md")
                .expect("candidate must end in SKILL.md");
            let (manifest, selected) = extract_manifest_from_zip(
                &bytes,
                Some(subdirectory),
                "taste-skill",
                COMMIT,
                None,
            )
            .expect("extract manifest through production selector");
            assert_eq!(selected.as_deref(), Some(subdirectory));
            total_manifest_bytes += manifest.len() as u64;

            let output_path = manifest_root.join(subdirectory).join("SKILL.md");
            fs::create_dir_all(output_path.parent().expect("manifest parent"))
                .expect("create manifest output directory");
            fs::write(&output_path, &manifest).expect("write manifest snapshot");

            let parsed = parse_skill_markdown(&manifest).expect("parse audit manifest");
            let source = GitHubSource {
                owner: "Leonxlnx".into(),
                repo: "taste-skill".into(),
                revision: None,
                subdirectory: Some(subdirectory.into()),
            };
            let record = finish_github_record(parsed, &source, COMMIT, Some(subdirectory))
                .expect("build audit record");
            content_hashes.insert(record.content_hash.clone());
            database
                .upsert_skill(&record)
                .expect("persist audit record in disposable store");
            relative_paths.push(candidate.relative.clone());
        }

        assert_eq!(total_manifest_bytes, MANIFEST_BYTES);
        assert_eq!(content_hashes.len(), MANIFEST_COUNT);
        let persisted = database
            .list_skills()
            .expect("list disposable store")
            .into_iter()
            .filter(|skill| {
                skill.source_revision.as_deref() == Some(COMMIT)
                    && skill.source.contains(COMMIT)
            })
            .count();
        assert_eq!(persisted, MANIFEST_COUNT);
        for relative in &relative_paths {
            assert!(manifest_root.join(relative).is_file());
        }
        fs::write(
            store_root.join("audit-summary.txt"),
            format!(
                "archive_bytes={ARCHIVE_BYTES}\nraw_entries={RAW_ENTRIES}\n\
                 declared_bytes={DECLARED_BYTES}\nmanifest_count={MANIFEST_COUNT}\n\
                 manifest_bytes={MANIFEST_BYTES}\npersisted={persisted}\ncommit={COMMIT}\n\
                 default_directory=skills/taste-copywriting\narchive_sha256={ARCHIVE_SHA256}\n"
            ),
        )
        .expect("write audit summary");
        println!(
            "REAL_ARCHIVE_AUDIT=PASS archive_bytes={ARCHIVE_BYTES} raw_entries={RAW_ENTRIES} \
             declared_bytes={DECLARED_BYTES} manifest_count={MANIFEST_COUNT} \
             manifest_bytes={MANIFEST_BYTES} persisted={persisted} store={}",
            store_root.display()
        );
        drop(temporary);
    }

}
