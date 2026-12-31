use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{LazyLock, Mutex};
use std::time::UNIX_EPOCH;

use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use walkdir::{DirEntry, WalkDir};

use crate::error::{CcError, CcResult};
use crate::models::{
    CommitSummary, GitStatus, IndexedFile, ProjectCommands, ProjectContextCard, RedactionNotice,
    RuleSummary, ScanIssue, ScanStats, SymbolRef, TechStack,
};
use crate::redactor::{placeholder_for_protected, protected_kind, redact_text};

pub const MAX_FILES: usize = 20_000;
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
const MAX_EXCERPT_CHARS: usize = 12_000;
const MAX_RULE_CHARS: usize = 800;

const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".agents",
    ".scratch-ref",
    ".scratch",
    ".spec-workflow",
    ".claude",
    ".codex",
    ".worktrees",
    ".turbo",
    ".cache",
    ".nuxt",
    ".svelte-kit",
    ".parcel-cache",
    "node_modules",
    "dist",
    "build",
    ".next",
    "__pycache__",
    "target",
    ".venv",
    "venv",
    "coverage",
    ".idea",
    "vendor",
    "out",
];

const BINARY_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "ico", "bmp", "pdf", "zip", "gz", "7z", "rar",
    "exe", "dll", "so", "dylib", "wasm", "mp3", "mp4", "mov", "avi", "woff", "woff2", "ttf",
    "otf", "eot", "class", "jar", "o", "a", "lib", "pdb",
];

#[derive(Debug, Clone)]
pub struct ScanOutput {
    pub card: ProjectContextCard,
    pub files: Vec<IndexedFile>,
    pub redactions: Vec<RedactionNotice>,
    pub seen_paths: Vec<String>,
}

struct ScanTask {
    absolute_path: PathBuf,
    relative_path: String,
    size_bytes: u64,
    mtime_ns: i128,
    language: String,
}

enum FileTaskOutcome {
    Indexed {
        file: IndexedFile,
        redactions: Vec<RedactionNotice>,
        text_for_manifest: Option<String>,
    },
    Skipped {
        issue: Option<ScanIssue>,
    },
}

static TS_SYMBOL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?(?:function|class|interface|type|enum)\s+([A-Za-z_$][A-Za-z0-9_$]*)|^\s*(?:export\s+)?const\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*(?:async\s*)?\(",
    )
    .expect("valid TypeScript symbol regex")
});
static PY_SYMBOL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:async\s+)?(?:def|class)\s+([A-Za-z_][A-Za-z0-9_]*)")
        .expect("valid Python symbol regex")
});
static RUST_SYMBOL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(?:fn|struct|enum|trait|type)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )
    .expect("valid Rust symbol regex")
});
static GO_SYMBOL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:func\s+(?:\([^)]*\)\s*)?([A-Za-z_][A-Za-z0-9_]*)|type\s+([A-Za-z_][A-Za-z0-9_]*)\s+)")
        .expect("valid Go symbol regex")
});
static JAVA_SYMBOL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:public\s+|protected\s+|private\s+)?(?:abstract\s+|final\s+|static\s+)?(?:class|interface|enum|record)\s+([A-Za-z_][A-Za-z0-9_]*)")
        .expect("valid Java symbol regex")
});

pub fn scan_project(root: &Path, scan_id: &str, generation: i64) -> CcResult<ScanOutput> {
    scan_project_with_limit(root, scan_id, generation, MAX_FILES)
}

fn scan_project_with_limit(
    root: &Path,
    scan_id: &str,
    generation: i64,
    max_files: usize,
) -> CcResult<ScanOutput> {
    let canonical_root = root
        .canonicalize()
        .map_err(|error| CcError::io("无法规范化项目目录", error))?;
    if !canonical_root.is_dir() {
        return Err(CcError::validation("项目路径不是目录"));
    }

    let scan_id = if scan_id.trim().is_empty() {
        uuid::Uuid::new_v4().to_string()
    } else {
        scan_id.to_string()
    };

    let mut card = ProjectContextCard::empty(canonical_root.to_string_lossy().to_string());
    card.scan_id = scan_id;
    card.index_generation = generation;

    let mut files = Vec::new();
    let mut redactions = Vec::new();
    let mut text_by_path: HashMap<String, String> = HashMap::new();
    let mut seen_paths = Vec::new();
    let mut key_files = BTreeSet::new();
    let mut symbols = Vec::new();
    let mut total_bytes = 0u64;
    let mut planned_bytes = 0u64;
    let mut skipped = 0usize;
    let mut seen = 0usize;
    let mut last_dir_for_issue: Option<String> = None;
    let mut tasks = Vec::new();

    for entry in WalkDir::new(&canonical_root)
        .follow_links(false)
        .sort_by(scan_entry_order)
        .into_iter()
        .filter_entry(should_keep_entry)
    {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let message = error.to_string();
                if last_dir_for_issue.as_deref() != Some(&message) {
                    card.issues.push(ScanIssue {
                        code: "WALK_ERROR".into(),
                        message,
                        path: None,
                    });
                    last_dir_for_issue = Some(error.to_string());
                }
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        if seen >= max_files {
            card.scan_stats.truncated = true;
            card.issues.push(ScanIssue {
                code: "SCAN_TRUNCATED".into(),
                message: format!("文件数超过上限 {max_files}，本次索引已截断"),
                path: None,
            });
            break;
        }

        seen += 1;
        let relative_path = relative_path(&canonical_root, entry.path());
        if is_key_file(&relative_path) {
            key_files.insert(relative_path.clone());
        }

        if let Some(kind) = protected_kind(&relative_path) {
            skipped += 1;
            redactions.push(RedactionNotice {
                relative_path: relative_path.clone(),
                line: 0,
                kind: kind.to_string(),
                placeholder: placeholder_for_protected(kind).to_string(),
            });
            continue;
        }

        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                skipped += 1;
                card.issues.push(ScanIssue {
                    code: "METADATA_ERROR".into(),
                    message: error.to_string(),
                    path: Some(relative_path),
                });
                continue;
            }
        };
        let size_bytes = metadata.len();
        if size_bytes > MAX_FILE_BYTES {
            skipped += 1;
            card.issues.push(ScanIssue {
                code: "FILE_TOO_LARGE".into(),
                message: format!("文件超过 {} KiB，未读取内容", MAX_FILE_BYTES / 1024),
                path: Some(relative_path),
            });
            continue;
        }
        if is_binary_extension(&relative_path) {
            skipped += 1;
            continue;
        }

        let mtime_ns = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos() as i128)
            .unwrap_or_default();
        let planned = planned_bytes.saturating_add(size_bytes);
        if planned > MAX_TOTAL_BYTES {
            skipped += 1;
            card.scan_stats.truncated = true;
            card.issues.push(ScanIssue {
                code: "SCAN_TRUNCATED".into(),
                message: "已读取总字节达到上限，本次索引已截断".into(),
                path: Some(relative_path),
            });
            break;
        }
        planned_bytes = planned;
        let language = language_for_path(&relative_path).to_string();
        tasks.push(ScanTask {
            absolute_path: entry.path().to_path_buf(),
            relative_path,
            size_bytes,
            mtime_ns,
            language,
        });
    }

    let outcomes = process_scan_tasks(&tasks);
    for (task, outcome) in tasks.into_iter().zip(outcomes) {
        match outcome {
            FileTaskOutcome::Indexed {
                file,
                redactions: file_redactions,
                text_for_manifest,
            } => {
                total_bytes = total_bytes.saturating_add(task.size_bytes);
                redactions.extend(file_redactions);
                symbols.extend(file.symbols.iter().cloned());
                if let Some(text) = text_for_manifest {
                    text_by_path.insert(task.relative_path.clone(), text);
                }
                seen_paths.push(task.relative_path);
                files.push(file);
            }
            FileTaskOutcome::Skipped { issue } => {
                skipped += 1;
                if let Some(issue) = issue {
                    card.issues.push(issue);
                }
            }
        }
    }

    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    seen_paths.sort();
    seen_paths.dedup();
    card.scan_stats = ScanStats {
        seen,
        indexed: files.len(),
        skipped,
        bytes: total_bytes,
        truncated: card.scan_stats.truncated,
    };
    let mut prioritized_key_files: Vec<String> = key_files.into_iter().collect();
    prioritized_key_files.sort_by(|left, right| {
        left.matches('/')
            .count()
            .cmp(&right.matches('/').count())
            .then_with(|| left.cmp(right))
    });
    card.key_files = prioritized_key_files.into_iter().take(80).collect();
    card.symbols = symbols;
    card.symbols.sort_by(|left, right| {
        left.file
            .cmp(&right.file)
            .then(left.line.cmp(&right.line))
            .then(left.name.cmp(&right.name))
    });
    card.symbols.dedup();
    card.rules = collect_rules(&text_by_path);
    card.tech_stack = detect_tech_stack(&canonical_root, &text_by_path, &seen_paths);
    card.commands = detect_commands(&canonical_root, &text_by_path, &card.tech_stack, &seen_paths);
    card.git_status = detect_git_status(&canonical_root, &mut card.issues);
    card.directory_digest = build_directory_digest(&files);
    card.indexed_at = chrono::Utc::now().to_rfc3339();

    redactions.sort_by(|left, right| {
        left.relative_path
            .cmp(&right.relative_path)
            .then(left.line.cmp(&right.line))
            .then(left.kind.cmp(&right.kind))
    });
    redactions.dedup();

    Ok(ScanOutput {
        card,
        files,
        redactions,
        seen_paths,
    })
}

fn process_scan_tasks(tasks: &[ScanTask]) -> Vec<FileTaskOutcome> {
    if tasks.is_empty() {
        return Vec::new();
    }
    let available = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1);
    let workers = available.min(16).min(tasks.len()).max(1);
    let slots = (0..tasks.len())
        .map(|_| Mutex::new(None::<FileTaskOutcome>))
        .collect::<Vec<_>>();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let slots = &slots;
            let next = &next;
            scope.spawn(move || loop {
                let index = next.fetch_add(1, AtomicOrdering::Relaxed);
                if index >= tasks.len() {
                    break;
                }
                let outcome = process_scan_task(&tasks[index]);
                *slots[index].lock().expect("scan result slot poisoned") = Some(outcome);
            });
        }
    });
    slots
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .expect("scan result slot poisoned")
                .expect("scan worker did not fill its result slot")
        })
        .collect()
}

fn process_scan_task(task: &ScanTask) -> FileTaskOutcome {
    let bytes = match fs::read(&task.absolute_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            return FileTaskOutcome::Skipped {
                issue: Some(ScanIssue {
                    code: "READ_ERROR".into(),
                    message: error.to_string(),
                    path: Some(task.relative_path.clone()),
                }),
            };
        }
    };
    if bytes.iter().take(8192).any(|byte| *byte == 0) {
        return FileTaskOutcome::Skipped { issue: None };
    }
    let original = String::from_utf8_lossy(&bytes);
    let redacted = redact_text(&task.relative_path, &original);
    let safe_excerpt: String = redacted.text.chars().take(MAX_EXCERPT_CHARS).collect();
    let file_symbols = extract_symbols(&task.relative_path, &task.language, &redacted.text);
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = hex::encode(hasher.finalize());
    let text_for_manifest =
        is_manifest_or_rule(&task.relative_path).then(|| redacted.text.clone());
    FileTaskOutcome::Indexed {
        file: IndexedFile {
            absolute_path: task.absolute_path.to_string_lossy().to_string(),
            relative_path: task.relative_path.clone(),
            size_bytes: task.size_bytes,
            mtime_ns: task.mtime_ns,
            sha256,
            language: task.language.clone(),
            safe_excerpt,
            symbols: file_symbols,
        },
        redactions: redacted.notices,
        text_for_manifest,
    }
}

fn should_keep_entry(entry: &DirEntry) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    if entry.file_type().is_dir() {
        return !IGNORED_DIRS.contains(&name.as_ref());
    }
    true
}

fn scan_entry_order(left: &DirEntry, right: &DirEntry) -> Ordering {
    fn priority(entry: &DirEntry) -> u8 {
        if entry.file_type().is_dir() {
            2
        } else if is_manifest_filename(entry.file_name().to_string_lossy().as_ref()) {
            0
        } else {
            1
        }
    }

    priority(left)
        .cmp(&priority(right))
        .then_with(|| left.file_name().cmp(right.file_name()))
}

fn is_manifest_filename(name: &str) -> bool {
    matches!(
        name,
        "package.json"
            | "requirements.txt"
            | "pyproject.toml"
            | "go.mod"
            | "Cargo.toml"
            | "pom.xml"
            | "build.gradle"
            | "build.gradle.kts"
            | "composer.json"
            | "Gemfile"
            | "yarn.lock"
            | "pnpm-lock.yaml"
            | "package-lock.json"
            | "bun.lock"
            | "bun.lockb"
            | "poetry.lock"
            | "uv.lock"
            | "go.sum"
    ) || name.ends_with(".csproj")
}

fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn extension(path: &str) -> &str {
    Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn is_binary_extension(path: &str) -> bool {
    BINARY_EXTENSIONS.contains(&extension(path).to_ascii_lowercase().as_str())
}

fn is_key_file(path: &str) -> bool {
    let name = file_name(path);
    matches!(
        name,
        "package.json"
            | "tsconfig.json"
            | "vite.config.ts"
            | "next.config.js"
            | "next.config.mjs"
            | "requirements.txt"
            | "pyproject.toml"
            | "go.mod"
            | "Cargo.toml"
            | "pom.xml"
            | "build.gradle"
            | "build.gradle.kts"
            | "composer.json"
            | "Gemfile"
            | "AGENTS.md"
            | "CLAUDE.md"
            | "CONTRIBUTING.md"
            | "README.md"
            | "main.tsx"
            | "main.ts"
            | "main.py"
            | "main.rs"
            | "main.go"
            | "app.tsx"
            | "App.tsx"
    ) || name.ends_with(".csproj")
        || name.starts_with("README")
        || name.starts_with("CONTRIBUTING")
}

fn is_manifest_or_rule(path: &str) -> bool {
    let name = file_name(path);
    is_key_file(path)
        || name == "yarn.lock"
        || name == "pnpm-lock.yaml"
        || name == "package-lock.json"
        || name == "bun.lock"
        || name == "Cargo.lock"
        || name == "poetry.lock"
        || name == "uv.lock"
        || name == "go.sum"
        || name == "composer.lock"
        || name == "Gemfile.lock"
        || path.starts_with(".cursor/rules/")
        || path == ".github/copilot-instructions.md"
}

pub fn language_for_path(path: &str) -> &'static str {
    match extension(path).to_ascii_lowercase().as_str() {
        "ts" | "tsx" | "mts" | "cts" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "py" => "Python",
        "rs" => "Rust",
        "go" => "Go",
        "java" | "kt" | "kts" => "Java/Kotlin",
        "cs" => "C#",
        "php" => "PHP",
        "rb" => "Ruby",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "css" | "scss" | "less" => "CSS",
        "html" | "htm" => "HTML",
        "json" => "JSON",
        "md" | "mdx" => "Markdown",
        "yml" | "yaml" => "YAML",
        "toml" => "TOML",
        "xml" => "XML",
        "sql" => "SQL",
        "sh" | "bash" | "zsh" => "Shell",
        "ps1" => "PowerShell",
        _ => "Text",
    }
}

pub fn extract_symbols(path: &str, language: &str, content: &str) -> Vec<SymbolRef> {
    let regex = match language {
        "TypeScript" | "JavaScript" | "Vue" | "Svelte" => &*TS_SYMBOL,
        "Python" => &*PY_SYMBOL,
        "Rust" => &*RUST_SYMBOL,
        "Go" => &*GO_SYMBOL,
        "Java/Kotlin" | "C#" => &*JAVA_SYMBOL,
        _ => return Vec::new(),
    };
    let mut symbols = Vec::new();
    for caps in regex.captures_iter(content) {
        let Some(matched) = (1..caps.len()).find_map(|index| caps.get(index)) else {
            continue;
        };
        let name = matched.as_str();
        if name.len() < 2 {
            continue;
        }
        let line = content[..matched.start()]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count()
            + 1;
        let kind = symbol_kind(content, matched.start(), matched.end());
        symbols.push(SymbolRef {
            name: name.to_string(),
            kind: kind.to_string(),
            file: path.to_string(),
            line,
        });
        if symbols.len() >= 200 {
            break;
        }
    }
    symbols
}

fn symbol_kind(content: &str, start: usize, end: usize) -> &'static str {
    let line_start = content[..start].rfind('\n').map(|index| index + 1).unwrap_or(0);
    let line_end = content[end..]
        .find('\n')
        .map(|offset| end + offset)
        .unwrap_or(content.len());
    let line = &content[line_start..line_end];
    let lower = line.to_ascii_lowercase();
    if lower.contains("class ") {
        "class"
    } else if lower.contains("interface ") {
        "interface"
    } else if lower.contains("struct ") {
        "struct"
    } else if lower.contains("trait ") {
        "trait"
    } else if lower.contains("enum ") {
        "enum"
    } else if lower.contains("type ") {
        "type"
    } else if lower.contains("fn ") || lower.contains("func ") || lower.contains("def ") {
        "function"
    } else {
        "symbol"
    }
}

fn collect_rules(text_by_path: &HashMap<String, String>) -> Vec<RuleSummary> {
    let mut rules = Vec::new();
    for (path, content) in text_by_path {
        let name = file_name(path);
        let root_level = !path.contains('/');
        let is_rule = (root_level
            && (matches!(name, "AGENTS.md" | "CLAUDE.md" | "CONTRIBUTING.md")
                || name.starts_with("README")
                || name.starts_with("CONTRIBUTING")))
            || path == ".github/copilot-instructions.md"
            || path.starts_with(".cursor/rules/");
        if !is_rule {
            continue;
        }
        rules.push(RuleSummary {
            file: path.clone(),
            summary: summarize(content, MAX_RULE_CHARS),
        });
    }
    rules.sort_by(|left, right| left.file.cmp(&right.file));
    rules.truncate(24);
    rules
}

fn summarize(content: &str, max_chars: usize) -> String {
    let mut lines = Vec::new();
    let mut used = 0usize;
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let remaining = max_chars.saturating_sub(used);
        if remaining == 0 {
            break;
        }
        let take: String = line.chars().take(remaining).collect();
        used += take.chars().count() + 1;
        lines.push(take);
        if lines.len() >= 8 {
            break;
        }
    }
    lines.join("\n")
}

fn detect_tech_stack(
    root: &Path,
    text_by_path: &HashMap<String, String>,
    seen_paths: &[String],
) -> TechStack {
    let mut stack = TechStack::default();
    let mut versions = BTreeMap::new();

    if let Some(package_text) = text_by_path.get("package.json")
        && let Ok(package) = serde_json::from_str::<Value>(package_text)
    {
        let has_typescript_declaration = text_by_path.get("package.json").is_some_and(|text| {
            text.contains("\"typescript\"") || text.contains("\"ts-node\"")
        }) || text_by_path.contains_key("tsconfig.json");
        stack.language = if has_typescript_declaration
            || seen_paths.iter().any(|path| {
                path.ends_with(".ts")
                    || path.ends_with(".tsx")
                    || path.ends_with(".mts")
                    || path.ends_with(".cts")
            })
        {
            "TypeScript".into()
        } else {
            "JavaScript".into()
        };
        let mut all_dependencies = BTreeMap::new();
        for section in ["dependencies", "devDependencies", "peerDependencies"] {
            if let Some(object) = package.get(section).and_then(Value::as_object) {
                for (name, version) in object {
                    if let Some(version) = version.as_str() {
                        all_dependencies.insert(name.clone(), version.to_string());
                    }
                }
            }
        }
        for key in [
            "react",
            "react-dom",
            "vue",
            "@angular/core",
            "svelte",
            "next",
            "nuxt",
            "express",
            "nest",
            "@nestjs/core",
            "vite",
            "typescript",
        ] {
            if let Some(version) = all_dependencies.get(key) {
                versions.insert(key.to_string(), version.clone());
            }
        }
        stack.framework = if all_dependencies.contains_key("next") {
            "Next.js"
        } else if all_dependencies.contains_key("nuxt") {
            "Nuxt"
        } else if all_dependencies.contains_key("react") {
            "React"
        } else if all_dependencies.contains_key("vue") {
            "Vue"
        } else if all_dependencies.contains_key("@angular/core") {
            "Angular"
        } else if all_dependencies.contains_key("svelte") {
            "Svelte"
        } else if all_dependencies.contains_key("@nestjs/core") || all_dependencies.contains_key("nest") {
            "Nest"
        } else if all_dependencies.contains_key("express") {
            "Express"
        } else {
            "Node.js"
        }
        .into();
        stack.package_manager = if seen_paths.iter().any(|path| path == "pnpm-lock.yaml") {
            "pnpm"
        } else if seen_paths.iter().any(|path| path == "yarn.lock") {
            "yarn"
        } else if seen_paths.iter().any(|path| path == "bun.lock" || path == "bun.lockb") {
            "bun"
        } else {
            "npm"
        }
        .into();
        stack.versions = versions;
        return stack;
    }

    let all_manifest_text = text_by_path
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_lowercase();

    if seen_paths.iter().any(|path| path == "pyproject.toml" || path == "requirements.txt") {
        stack.language = "Python".into();
        stack.framework = if all_manifest_text.contains("fastapi") {
            "FastAPI"
        } else if all_manifest_text.contains("django") {
            "Django"
        } else if all_manifest_text.contains("flask") {
            "Flask"
        } else {
            "Python"
        }
        .into();
        stack.package_manager = if seen_paths.iter().any(|path| path == "uv.lock") {
            "uv"
        } else if seen_paths.iter().any(|path| path == "poetry.lock") {
            "poetry"
        } else {
            "pip"
        }
        .into();
        for version in extract_versions_python(&all_manifest_text) {
            stack.versions.insert(version.0, version.1);
        }
    } else if seen_paths.iter().any(|path| path == "Cargo.toml") {
        stack.language = "Rust".into();
        stack.framework = if all_manifest_text.contains("tauri") {
            "Tauri"
        } else {
            "Rust"
        }
        .into();
        stack.package_manager = "cargo".into();
    } else if seen_paths.iter().any(|path| path == "go.mod") {
        stack.language = "Go".into();
        stack.framework = if all_manifest_text.contains("gin-gonic") {
            "Gin"
        } else if all_manifest_text.contains("labstack/echo") {
            "Echo"
        } else if all_manifest_text.contains("gofiber") {
            "Fiber"
        } else {
            "Go"
        }
        .into();
        stack.package_manager = "go modules".into();
    } else if seen_paths.iter().any(|path| path == "pom.xml" || path == "build.gradle" || path == "build.gradle.kts") {
        stack.language = "Java".into();
        stack.framework = if all_manifest_text.contains("spring") {
            "Spring"
        } else {
            "Java"
        }
        .into();
        stack.package_manager = if seen_paths.iter().any(|path| path == "pom.xml") {
            "maven"
        } else {
            "gradle"
        }
        .into();
    } else if seen_paths.iter().any(|path| path.ends_with(".csproj")) {
        stack.language = "C#".into();
        stack.framework = if seen_paths.iter().any(|path| path.ends_with(".csproj")) {
            "ASP.NET"
        } else {
            ".NET"
        }
        .into();
        stack.package_manager = "dotnet".into();
    } else if seen_paths.iter().any(|path| path == "composer.json") {
        stack.language = "PHP".into();
        stack.framework = "PHP".into();
        stack.package_manager = "composer".into();
    } else if seen_paths.iter().any(|path| path == "Gemfile") {
        stack.language = "Ruby".into();
        stack.framework = if all_manifest_text.contains("rails") {
            "Rails"
        } else {
            "Ruby"
        }
        .into();
        stack.package_manager = "bundler".into();
    } else {
        let mut counts = BTreeMap::<&str, usize>::new();
        for language in seen_paths.iter().map(|path| language_for_path(path)) {
            if language != "Text" && !is_non_code_language(language) {
                *counts.entry(language).or_default() += 1;
            }
        }
        if counts.is_empty() {
            for language in seen_paths.iter().map(|path| language_for_path(path)) {
                if language != "Text" {
                    *counts.entry(language).or_default() += 1;
                }
            }
        }
        let language = counts
            .into_iter()
            .max_by(|left, right| {
                left.1
                    .cmp(&right.1)
                    .then_with(|| right.0.cmp(left.0))
            })
            .map(|(language, _)| language)
            .unwrap_or("Text");
        stack.language = language.into();
        stack.framework = String::new();
        stack.package_manager = String::new();
    }
    let _ = root;
    stack
}

fn is_non_code_language(language: &str) -> bool {
    matches!(
        language,
        "Markdown" | "JSON" | "YAML" | "TOML" | "XML" | "CSS" | "HTML" | "Shell" | "PowerShell"
    )
}

fn extract_versions_python(text: &str) -> Vec<(String, String)> {
    static VERSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^\s*([a-zA-Z0-9_-]+)\s*([=~!<>]=)\s*([0-9][0-9A-Za-z.\-]*)").expect("valid python version regex"));
    VERSION
        .captures_iter(text)
        .filter_map(|caps| {
            Some((
                caps.get(1)?.as_str().to_ascii_lowercase(),
                format!("{} {}", &caps[2], &caps[3]),
            ))
        })
        .take(12)
        .collect()
}

fn detect_commands(
    root: &Path,
    text_by_path: &HashMap<String, String>,
    stack: &TechStack,
    seen_paths: &[String],
) -> ProjectCommands {
    let mut commands = ProjectCommands::default();
    match stack.language.as_str() {
        "TypeScript" | "JavaScript" => {
            let package = text_by_path
                .get("package.json")
                .and_then(|text| serde_json::from_str::<Value>(text).ok());
            let scripts = package
                .as_ref()
                .and_then(|value| value.get("scripts"))
                .and_then(Value::as_object);
            let manager = if stack.package_manager.is_empty() {
                "npm"
            } else {
                stack.package_manager.as_str()
            };
            let prefix = if manager == "npm" { "npm run" } else { manager };
            commands.install = if manager == "npm" {
                "npm install".into()
            } else {
                format!("{manager} install")
            };
            for (field, script) in [
                (&mut commands.dev, "dev"),
                (&mut commands.build, "build"),
                (&mut commands.test, "test"),
                (&mut commands.lint, "lint"),
            ] {
                let exists = scripts
                    .map(|scripts| scripts.contains_key(script))
                    .unwrap_or(false);
                if exists {
                    *field = if script == "test" && manager == "npm" {
                        "npm test".into()
                    } else {
                        format!("{prefix} {script}")
                    };
                }
            }
            if commands.test.is_empty() {
                commands.test = format!("{prefix} test");
            }
        }
        "Python" => {
            commands.install = if seen_paths.iter().any(|path| path == "uv.lock") {
                "uv sync".into()
            } else if seen_paths.iter().any(|path| path == "poetry.lock") {
                "poetry install".into()
            } else if seen_paths.iter().any(|path| path == "requirements.txt") {
                "python -m pip install -r requirements.txt".into()
            } else {
                "python -m pip install -e .".into()
            };
            commands.dev = "python -m <module>".into();
            commands.build = "python -m build".into();
            commands.test = if seen_paths.iter().any(|path| path == "uv.lock") {
                "uv run pytest".into()
            } else if seen_paths.iter().any(|path| path == "poetry.lock") {
                "poetry run pytest".into()
            } else {
                "python -m pytest".into()
            };
            commands.lint = "ruff check .".into();
        }
        "Rust" => {
            commands.install = "cargo fetch".into();
            commands.dev = "cargo run".into();
            commands.build = "cargo build".into();
            commands.test = "cargo test".into();
            commands.lint = "cargo clippy --all-targets".into();
        }
        "Go" => {
            commands.install = "go mod download".into();
            commands.dev = "go run .".into();
            commands.build = "go build ./...".into();
            commands.test = "go test ./...".into();
            commands.lint = "go vet ./...".into();
        }
        "Java" => {
            if stack.package_manager == "maven" {
                commands.install = "mvn dependency:go-offline".into();
                commands.build = "mvn package".into();
                commands.test = "mvn test".into();
                commands.dev = "mvn spring-boot:run".into();
                commands.lint = "mvn verify".into();
            } else {
                commands.install = "./gradlew dependencies".into();
                commands.build = "./gradlew build".into();
                commands.test = "./gradlew test".into();
                commands.dev = "./gradlew bootRun".into();
                commands.lint = "./gradlew check".into();
            }
        }
        "C#" => {
            commands.install = "dotnet restore".into();
            commands.build = "dotnet build".into();
            commands.test = "dotnet test".into();
            commands.dev = "dotnet run".into();
            commands.lint = "dotnet format --verify-no-changes".into();
        }
        "PHP" => {
            commands.install = "composer install".into();
            commands.test = "vendor/bin/phpunit".into();
        }
        "Ruby" => {
            commands.install = "bundle install".into();
            commands.test = "bundle exec rspec".into();
        }
        _ => {}
    }
    let _ = root;
    commands
}

fn detect_git_status(root: &Path, issues: &mut Vec<ScanIssue>) -> GitStatus {
    let has_git = root.join(".git").exists();
    let branch = run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    if has_git && branch.is_empty() {
        issues.push(ScanIssue {
            code: "GIT_UNAVAILABLE".into(),
            message: "无法读取 Git 分支；请确认本机已安装 git 且仓库可读".into(),
            path: None,
        });
    }
    let mut recent_commits = Vec::new();
    if let Some(log) = run_git(
        root,
        &["log", "-10", "--pretty=format:%h%x1f%s%x1f%cI"],
    ) {
        for line in log.lines() {
            let mut parts = line.split('\u{1f}');
            let hash = parts.next().unwrap_or_default().trim();
            let summary = parts.next().unwrap_or_default().trim();
            let time = parts.next().unwrap_or_default().trim();
            if !hash.is_empty() {
                recent_commits.push(CommitSummary {
                    hash: hash.to_string(),
                    summary: summary.to_string(),
                    time: time.to_string(),
                });
            }
        }
    }
    let dirty_files = run_git(root, &["status", "--short"])
        .map(|status| {
            status
                .lines()
                .filter_map(|line| line.get(3..).map(str::trim))
                .filter(|path| !path.is_empty())
                .take(100)
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut diffs = Vec::new();
    if let Some(stat) = run_git(root, &["diff", "--stat", "--", "."]) {
        if !stat.trim().is_empty() {
            diffs.push(stat);
        }
    }
    if let Some(stat) = run_git(root, &["diff", "--cached", "--stat", "--", "."]) {
        if !stat.trim().is_empty() {
            diffs.push(format!("staged:\n{stat}"));
        }
    }
    let diff_summary: String = diffs.join("\n").chars().take(1200).collect();
    GitStatus {
        branch,
        recent_commits,
        dirty_files,
        diff_summary,
    }
}

fn run_git(root: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn build_directory_digest(files: &[IndexedFile]) -> String {
    let mut groups: BTreeMap<String, (usize, BTreeSet<String>)> = BTreeMap::new();
    for file in files {
        let mut components = file.relative_path.split('/');
        let first = components.next().unwrap_or(".");
        let group = if components.next().is_some() {
            format!("{first}/")
        } else {
            ".".to_string()
        };
        let entry = groups.entry(group).or_default();
        entry.0 += 1;
        entry.1.insert(file.language.clone());
    }
    groups
        .into_iter()
        .take(32)
        .map(|(group, (count, languages))| {
            format!(
                "{group} {count} files ({})",
                languages.into_iter().collect::<Vec<_>>().join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn canonical_project_path(raw: &str) -> CcResult<PathBuf> {
    let path = PathBuf::from(raw.trim());
    if raw.trim().is_empty() || !path.is_absolute() {
        return Err(CcError::validation("项目路径必须是绝对目录路径"));
    }
    let canonical = dunce::canonicalize(&path)
        .map_err(|error| CcError::io("无法访问项目目录", error))?;
    if !canonical.is_dir() {
        return Err(CcError::validation("项目路径不是目录"));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn scans_react_project_and_never_reads_secret_files() {
        let temp = TempDir::new().expect("temp dir");
        let root = temp.path();
        fs::create_dir_all(root.join("src/pages/Login")).unwrap();
        fs::write(
            root.join("package.json"),
            r#"{
  "scripts": {"dev": "vite", "build": "tsc && vite build", "test": "vitest"},
  "dependencies": {"react": "^19.0.0"},
  "devDependencies": {"vite": "^7.0.0", "typescript": "^5.9.0"}
}"#,
        )
        .unwrap();
        fs::write(root.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'").unwrap();
        fs::write(root.join("AGENTS.md"), "# Rules\nKeep changes small.").unwrap();
        fs::write(
            root.join("src/pages/Login/LoginPage.tsx"),
            "export function LoginPage() {\n  return <form />;\n}\n",
        )
        .unwrap();
        let secret_value = ["fixture", "env", "value"].concat();
        fs::write(root.join(".env"), format!("API_KEY={secret_value}\n")).unwrap();

        let output = scan_project(root, "scan-1", 1).expect("scan succeeds");

        assert_eq!(output.card.scan_id, "scan-1");
        assert_eq!(output.card.tech_stack.language, "TypeScript");
        assert_eq!(output.card.tech_stack.framework, "React");
        assert_eq!(output.card.tech_stack.package_manager, "pnpm");
        assert_eq!(output.card.commands.test, "pnpm test");
        assert!(output.card.rules.iter().any(|rule| rule.file == "AGENTS.md"));
        assert!(output.card.symbols.iter().any(|symbol| symbol.name == "LoginPage"));
        assert!(output.files.iter().all(|file| file.relative_path != ".env"));
        assert!(output.files.iter().all(|file| !file.safe_excerpt.contains(&secret_value)));
        assert!(output.redactions.iter().any(|notice| notice.relative_path == ".env"));
    }

    #[test]
    fn scans_python_project_and_extracts_symbols() {
        let temp = TempDir::new().expect("temp dir");
        let root = temp.path();
        fs::create_dir_all(root.join("app")).unwrap();
        fs::write(root.join("requirements.txt"), "fastapi==0.115.0\nuvicorn==0.30.0\n").unwrap();
        fs::write(
            root.join("app/main.py"),
            "from fastapi import FastAPI\napp = FastAPI()\n\n@app.get('/health')\ndef health():\n    return {'ok': True}\n",
        )
        .unwrap();

        let output = scan_project(root, "scan-py", 1).expect("scan succeeds");
        assert_eq!(output.card.tech_stack.language, "Python");
        assert_eq!(output.card.tech_stack.framework, "FastAPI");
        assert_eq!(output.card.commands.test, "python -m pytest");
        assert!(output.card.symbols.iter().any(|symbol| symbol.name == "health"));
    }

    #[test]
    fn prioritizes_root_manifest_before_document_directories_when_truncated() {
        let temp = TempDir::new().expect("temp dir");
        let root = temp.path();
        fs::write(
            root.join("package.json"),
            r#"{
  "scripts": {"test": "vitest"},
  "dependencies": {"react": "^19.0.0"},
  "devDependencies": {"typescript": "^5.9.0"}
}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("aaa-docs")).unwrap();
        for index in 0..20 {
            fs::write(
                root.join("aaa-docs").join(format!("note-{index:02}.md")),
                "# Notes",
            )
            .unwrap();
        }

        let output = scan_project_with_limit(root, "scan-priority", 1, 3).expect("scan succeeds");

        assert!(output.card.scan_stats.truncated);
        assert_eq!(output.card.tech_stack.language, "TypeScript");
        assert_eq!(output.card.tech_stack.framework, "React");
        assert_eq!(output.card.tech_stack.package_manager, "npm");
        assert_eq!(output.card.commands.test, "npm test");
    }

    #[test]
    fn falls_back_to_the_most_common_code_language_not_markdown() {
        let temp = TempDir::new().expect("temp dir");
        let root = temp.path();
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        for index in 0..3 {
            fs::write(root.join("docs").join(format!("guide-{index}.md")), "# Guide").unwrap();
            fs::write(
                root.join("src").join(format!("module-{index}.ts")),
                "export const value = 1;\n",
            )
            .unwrap();
        }
        fs::write(
            root.join("src").join("component.tsx"),
            "export function Component() { return null; }\n",
        )
        .unwrap();

        let output = scan_project(root, "scan-fallback", 1).expect("scan succeeds");

        assert_eq!(output.card.tech_stack.language, "TypeScript");
    }

    #[test]
    fn ignores_agent_worktrees_and_keeps_only_root_level_rules() {
        let temp = TempDir::new().expect("temp dir");
        let root = temp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::create_dir_all(root.join(".agents/worktrees/dsh-note/alchemy")).unwrap();
        fs::create_dir_all(root.join(".scratch-ref/mygo")).unwrap();
        fs::create_dir_all(root.join(".cursor/rules")).unwrap();
        fs::write(
            root.join("package.json"),
            r#"{
  "scripts": {"dev": "vite", "build": "vite build"},
  "dependencies": {"react": "^19.0.0", "react-dom": "^19.0.0"},
  "devDependencies": {"typescript": "^5.9.0", "vite": "^7.0.0"}
}"#,
        )
        .unwrap();
        fs::write(root.join("AGENTS.md"), "# Root rules\nKeep changes focused.").unwrap();
        fs::write(root.join("README.md"), "# Real project").unwrap();
        fs::write(root.join(".agents/worktrees/dsh-note/alchemy/AGENTS.md"), "# Worktree rule").unwrap();
        fs::write(root.join(".scratch-ref/mygo/AGENTS.md"), "# Scratch rule").unwrap();
        fs::write(root.join("docs/AGENTS.md"), "# Nested rule").unwrap();
        fs::write(root.join(".cursor/rules/frontend.mdc"), "Use the existing design system.").unwrap();
        fs::write(root.join("src/main.tsx"), "export function App() { return null; }\n").unwrap();

        let output = scan_project(root, "scan-ignore", 1).expect("scan succeeds");

        assert_eq!(output.card.tech_stack.language, "TypeScript");
        assert_eq!(output.card.tech_stack.framework, "React");
        let rule_files: Vec<&str> = output
            .card
            .rules
            .iter()
            .map(|rule| rule.file.as_str())
            .collect();
        assert_eq!(rule_files, vec![".cursor/rules/frontend.mdc", "AGENTS.md", "README.md"]);
        assert!(output
            .files
            .iter()
            .all(|file| !file.relative_path.starts_with(".agents/")));
        assert!(output
            .files
            .iter()
            .all(|file| !file.relative_path.starts_with(".scratch-ref/")));
    }

    #[test]
    fn rejects_relative_project_paths() {
        let error = canonical_project_path("relative/project").expect_err("must reject");
        assert_eq!(error.code, "VALIDATION_ERROR");
    }
}
