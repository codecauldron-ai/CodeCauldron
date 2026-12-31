use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::models::{
    Citation, GenerateRequest, GenerateResult, IndexedFile, ProjectContextCard,
    PromptSectionValue, RedactionNotice, SectionKey, UsageSummary,
};
use crate::redactor::{
    PRIVATE_KEY_PLACEHOLDER, SECRET_PLACEHOLDER, URL_CREDENTIAL_PLACEHOLDER, redact_text,
};
use crate::scoring::score_prompt;

const MAX_CITATION_CHARS: usize = 1_400;
const DEFAULT_TOP_K: usize = 8;
const MAX_TOP_K: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillInstruction {
    pub id: String,
    pub name: String,
    pub instruction: String,
}

pub fn query_terms(query: &str) -> Vec<String> {
    let lower = query.to_lowercase();
    let mut terms = BTreeSet::new();
    for token in lower.split(|character: char| !character.is_alphanumeric()) {
        if token.chars().count() >= 2 && !is_stop_word(token) {
            terms.insert(token.to_string());
        }
    }

    for (needle, expansions) in [
        ("登录", &["login", "signin", "auth", "page"][..]),
        ("注册", &["register", "signup", "auth", "page"][..]),
        ("首页", &["home", "index", "page"][..]),
        ("设置", &["setting", "config", "preference"][..]),
        ("订单", &["order", "checkout"][..]),
        ("支付", &["pay", "payment", "checkout"][..]),
        ("用户", &["user", "profile", "account"][..]),
        ("商品", &["product", "item", "catalog"][..]),
        ("搜索", &["search", "filter"][..]),
        ("接口", &["api", "route", "controller", "handler"][..]),
        ("报错", &["error", "exception", "bug", "fix"][..]),
        ("错误", &["error", "exception", "bug"][..]),
        ("测试", &["test", "spec"][..]),
        ("美化", &["style", "css", "layout", "component", "page"][..]),
        ("样式", &["style", "css", "theme", "layout"][..]),
        ("页面", &["page", "view", "screen", "component"][..]),
        ("按钮", &["button", "component"][..]),
        ("表格", &["table", "grid", "list"][..]),
        ("表单", &["form", "input", "field"][..]),
        ("性能", &["performance", "perf", "cache"][..]),
        ("安全", &["security", "auth", "validation"][..]),
        ("数据库", &["database", "db", "migration", "model"][..]),
        ("移动端", &["mobile", "responsive", "breakpoint"][..]),
    ] {
        if lower.contains(needle) {
            for expansion in expansions {
                terms.insert((*expansion).to_string());
            }
        }
    }
    terms.into_iter().collect()
}

fn is_stop_word(token: &str) -> bool {
    matches!(
        token,
        "the" | "a" | "an" | "to" | "of" | "and" | "or" | "in" | "on" | "for" | "with" | "这个" | "一下" | "帮我" | "请"
    )
}

pub fn retrieve_files(files: &[IndexedFile], query: &str, top_k: usize) -> Vec<Citation> {
    let terms = query_terms(query);
    let top_k = top_k.clamp(1, MAX_TOP_K);
    let effective_top_k = if top_k == 0 { DEFAULT_TOP_K } else { top_k };
    let mut scored = Vec::new();

    for file in files {
        let path_lower = file.relative_path.to_lowercase();
        let excerpt_lower = file.safe_excerpt.to_lowercase();
        let symbol_names = file
            .symbols
            .iter()
            .map(|symbol| symbol.name.to_lowercase())
            .collect::<Vec<_>>();
        let mut score = 0.0f64;
        let mut matched_terms = Vec::new();

        for term in &terms {
            let mut matched = false;
            if path_lower.contains(term) {
                score += 6.0 + (term.chars().count().min(12) as f64) * 0.25;
                matched = true;
            }
            if symbol_names.iter().any(|name| name.contains(term)) {
                score += 4.0;
                matched = true;
            }
            let occurrences = excerpt_lower.matches(term).take(4).count();
            if occurrences > 0 {
                score += occurrences as f64 * 1.25;
                matched = true;
            }
            if matched {
                matched_terms.push(term.clone());
            }
        }

        if score > 0.0 {
            scored.push((score, file, matched_terms));
        }
    }

    scored.sort_by(|left, right| {
        right
            .0
            .partial_cmp(&left.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.1.relative_path.cmp(&right.1.relative_path))
    });

    scored
        .into_iter()
        .take(effective_top_k)
        .map(|(score, file, terms)| citation_for_file(file, &terms, score))
        .collect()
}

fn citation_for_file(file: &IndexedFile, terms: &[String], score: f64) -> Citation {
    let lines = file.safe_excerpt.lines().collect::<Vec<_>>();
    let best_index = lines
        .iter()
        .enumerate()
        .max_by_key(|(_, line)| {
            let lower = line.to_lowercase();
            terms
                .iter()
                .map(|term| lower.matches(term).count())
                .sum::<usize>()
        })
        .map(|(index, _)| index)
        .unwrap_or(0);
    let start = best_index.saturating_sub(2);
    let end = (start + 8).min(lines.len()).max((best_index + 1).min(lines.len()));
    let excerpt = if lines.is_empty() {
        file.safe_excerpt.chars().take(MAX_CITATION_CHARS).collect()
    } else {
        lines[start..end]
            .join("\n")
            .chars()
            .take(MAX_CITATION_CHARS)
            .collect()
    };
    let symbol = file
        .symbols
        .iter()
        .find(|symbol| terms.iter().any(|term| symbol.name.to_lowercase().contains(term)))
        .or_else(|| file.symbols.first())
        .map(|symbol| symbol.name.clone());
    Citation {
        relative_path: file.relative_path.clone(),
        start_line: start + 1,
        end_line: end.max(start + 1),
        symbol,
        excerpt,
        score: (score * 100.0).round() / 100.0,
    }
}

pub fn generate_offline(
    request: &GenerateRequest,
    context: &ProjectContextCard,
    files: &[IndexedFile],
    skills: &[SkillInstruction],
) -> GenerateResult {
    let original = request.original_request.trim();
    let citations = retrieve_files(files, original, request.top_k);
    let language = if contains_cjk(original) { "zh" } else { "en" };
    let heat = match request.heat.as_str() {
        "quick" | "standard" | "deep" => request.heat.as_str(),
        _ => "standard",
    };
    let locked = request
        .locked_sections
        .iter()
        .filter_map(|key| SectionKey::from_str(key))
        .collect::<BTreeSet<_>>();

    let mut sections = build_sections(request, context, &citations, skills, language, heat);
    apply_locked_sections(&mut sections, request, &locked);

    let mut change_notes = Vec::new();
    if heat != "quick" {
        change_notes = fill_missing_sections(
            &mut sections,
            context,
            &citations,
            language,
            &locked,
        );
    }

    let title_language = if language == "zh" { "zh" } else { "en" };
    set_titles(&mut sections, title_language);
    let score = score_prompt(&sections, context, &citations, original);
    let prompt = render_prompt(&sections);
    let redactions = collect_redaction_notices(&citations);
    let mut warnings = Vec::new();
    if citations.is_empty() {
        warnings.push(if language == "zh" {
            "未检索到与当前需求直接相关的文件，请先选择或补充上下文后重新生成。".into()
        } else {
            "No directly relevant files were retrieved. Refine the request or refresh context.".into()
        });
    }
    if context.scan_stats.truncated {
        warnings.push(if language == "zh" {
            "项目扫描达到上限，上下文可能不完整。".into()
        } else {
            "The project scan reached a limit; context may be incomplete.".into()
        });
    }
    if heat == "quick"
        && (score.acceptance_testability < 8 || score.constraint_completeness < 8)
    {
        warnings.push(if language == "zh" {
            "一转模式未执行完整补齐，可切换到三转或九转后重新生成。".into()
        } else {
            "Quick mode skips full completion. Switch to Standard or Deep to fill gaps.".into()
        });
    }

    GenerateResult {
        generation_id: uuid::Uuid::new_v4().to_string(),
        prompt,
        sections,
        score,
        citations,
        redactions,
        usage: UsageSummary::default(),
        warnings,
        change_notes,
    }
}

fn build_sections(
    request: &GenerateRequest,
    context: &ProjectContextCard,
    citations: &[Citation],
    skills: &[SkillInstruction],
    language: &str,
    heat: &str,
) -> Vec<PromptSectionValue> {
    let original = request.original_request.trim();
    let zh = language == "zh";
    let lower = original.to_lowercase();
    let is_ui = contains_any(
        &lower,
        &[
            "美化", "样式", "页面", "界面", "布局", "视觉", "登录页", "组件", "ui", "style",
            "layout", "redesign", "css",
        ],
    );
    let is_bug = contains_any(
        &lower,
        &["报错", "错误", "异常", "崩溃", "bug", "error", "exception", "fix", "修复", "失败"],
    );
    let is_api = contains_any(
        &lower,
        &["接口", "api", "endpoint", "route", "controller", "数据库", "query", "schema"],
    );
    let is_test = contains_any(&lower, &["测试", "test", "coverage", "用例", "spec"]);
    let bullet_limit = match heat {
        "quick" => 2,
        "deep" => 4,
        _ => 3,
    };

    let goal = if zh {
        format!("在不破坏现有功能的前提下，{original}，并交付可验证、可复现的结果。")
    } else {
        let sentence = original.trim_end_matches(['.', '!', '?']);
        format!("Without breaking existing behavior, {sentence}, and deliver a verifiable result.")
    };

    let mut background_zh = Vec::new();
    let mut background_en = Vec::new();
    let stack_label = match (
        context.tech_stack.framework.trim().is_empty(),
        context.tech_stack.language.trim().is_empty(),
    ) {
        (true, true) => "尚未识别技术栈".to_string(),
        (true, false) => context.tech_stack.language.clone(),
        (false, true) => context.tech_stack.framework.clone(),
        (false, false) => format!("{} / {}", context.tech_stack.framework, context.tech_stack.language),
    };
    background_zh.push(format!("项目栈：{stack_label}。"));
    background_en.push(format!("Project stack: {stack_label}."));
    if !context.tech_stack.versions.is_empty() {
        let versions = context
            .tech_stack
            .versions
            .iter()
            .take(6)
            .map(|(name, version)| format!("{name} {version}"))
            .collect::<Vec<_>>()
            .join("、");
        background_zh.push(format!("关键版本：{versions}。"));
        background_en.push(format!("Key versions: {versions}."));
    }
    if !context.tech_stack.package_manager.is_empty() {
        background_zh.push(format!("包管理器：{}。", context.tech_stack.package_manager));
        background_en.push(format!("Package manager: {}.", context.tech_stack.package_manager));
    }
    let mut commands = Vec::new();
    if !context.commands.test.is_empty() {
        commands.push(format!("测试 `{}`", context.commands.test));
    }
    if !context.commands.build.is_empty() {
        commands.push(format!("构建 `{}`", context.commands.build));
    }
    if !commands.is_empty() {
        background_zh.push(format!("仓库命令：{}。", commands.join("，")));
        background_en.push(format!("Repository commands: {}.", commands.join(", ")));
    }
    for rule in context.rules.iter().take(3) {
        let summary: String = rule.summary.lines().next().unwrap_or_default().chars().take(180).collect();
        background_zh.push(format!("项目规则 `{}`：{summary}", rule.file));
        background_en.push(format!("Project rule `{}`: {summary}", rule.file));
    }
    if citations.is_empty() {
        background_zh.push("关键词检索未命中直接相关文件，需先从目录树和入口文件确认真实实现位置。".into());
        background_en.push("Keyword retrieval found no directly relevant file; locate the real implementation from the directory digest and entry points first.".into());
    } else {
        let refs = citations
            .iter()
            .take(6)
            .map(|citation| format!("`{}:{}-{}`", citation.relative_path, citation.start_line, citation.end_line))
            .collect::<Vec<_>>()
            .join("、");
        background_zh.push(format!("相关文件：{refs}。"));
        background_en.push(format!("Relevant files: {refs}."));
    }
    if !context.git_status.branch.is_empty() {
        let dirty = context.git_status.dirty_files.len();
        let latest = context
            .git_status
            .recent_commits
            .first()
            .map(|commit| redact_text("git-log", &commit.summary).text)
            .unwrap_or_default();
        let mut text_zh = format!("当前分支 `{}`，{dirty} 个未提交文件", context.git_status.branch);
        let mut text_en = format!("Current branch `{}` with {dirty} dirty files", context.git_status.branch);
        if !latest.is_empty() {
            text_zh.push_str(&format!("；最近提交：{latest}"));
            text_en.push_str(&format!("; latest commit: {latest}"));
        }
        text_zh.push('。');
        text_en.push('.');
        background_zh.push(text_zh);
        background_en.push(text_en);
    }

    let mut requirements_zh = Vec::new();
    let mut requirements_en = Vec::new();
    if is_ui {
        requirements_zh.extend([
            "先阅读相关页面、样式和共用组件，沿用项目现有设计令牌与信息层级，不另起一套设计系统。".into(),
            "保留现有字段、校验规则、路由和提交契约，重做视觉层级、间距、排版与交互反馈。".into(),
            "补齐桌面与窄屏布局、键盘焦点、加载/空/错误状态和 prefers-reduced-motion 处理。".into(),
            "不修改与需求无关的全局主题、认证接口或依赖。".into(),
        ]);
        requirements_en.extend([
            "Read the related page, styles, and shared components; reuse the existing design tokens and hierarchy.".into(),
            "Preserve fields, validation, routes, and submission contracts while improving hierarchy, spacing, typography, and feedback.".into(),
            "Cover desktop and narrow layouts, keyboard focus, loading/empty/error states, and prefers-reduced-motion.".into(),
            "Do not change unrelated global themes, authentication contracts, or dependencies.".into(),
        ]);
    } else if is_bug {
        requirements_zh.extend([
            "先稳定复现问题，记录原始错误、触发步骤、环境与退出码；复现失败时先解决复现问题。".into(),
            "从错误原文定位根因和调用链，说明最小修复为什么有效，不掩盖异常或吞掉错误。".into(),
            "修复后运行最窄的回归验证，再覆盖相邻契约与边界输入。".into(),
            "只修改与根因直接相关的文件，保留无关行为和接口兼容性。".into(),
        ]);
        requirements_en.extend([
            "Reproduce the bug first and record the original error, steps, environment, and exit code.".into(),
            "Locate the root cause and call path from the original error, then explain why the minimal fix works without swallowing errors.".into(),
            "Run the narrowest regression check, then cover adjacent contracts and boundary inputs.".into(),
            "Limit changes to files directly related to the root cause and preserve unrelated behavior.".into(),
        ]);
    } else if is_api {
        requirements_zh.extend([
            "先确认接口契约、调用方和现有错误模型，保持字段名、状态码与兼容性。".into(),
            "补齐输入校验、失败处理、权限/边界检查和可观察的错误信息，不泄露密钥。".into(),
            "覆盖成功、失败、边界输入和回归场景，并保留可复现命令与响应证据。".into(),
            "涉及数据变更时提供迁移与回滚路径，不绕过参数化查询或输出编码。".into(),
        ]);
        requirements_en.extend([
            "Confirm the API contract, callers, and existing error model; preserve field names, status codes, and compatibility.".into(),
            "Add input validation, failure handling, authorization/boundary checks, and observable errors without leaking secrets.".into(),
            "Cover success, failure, boundary inputs, and regressions with reproducible commands and response evidence.".into(),
            "For data changes, provide migration and rollback steps and keep parameterized queries and output encoding.".into(),
        ]);
    } else if is_test {
        requirements_zh.extend([
            "先识别现有测试框架、测试命令和可测试边界，不引入不必要的测试依赖。".into(),
            "为关键分支与边界条件补测试，测试名称说明断言，失败信息指出原因。".into(),
            "隔离网络、时钟和随机性；只在关键路径保留端到端测试。".into(),
            "提供失败前/后或覆盖分支证据，并保持既有测试通过。".into(),
        ]);
        requirements_en.extend([
            "Identify the current test framework, command, and seams without adding unnecessary dependencies.".into(),
            "Add tests for critical branches and boundaries; names state the assertion and failures state the cause.".into(),
            "Isolate network, clock, and randomness; keep end-to-end coverage focused on critical paths.".into(),
            "Show failing-before/passing-after or branch evidence and keep existing tests green.".into(),
        ]);
    } else {
        requirements_zh.extend([
            "先读取相关实现、规则和调用方，明确输入、输出和不能破坏的现有契约。".into(),
            "把需求拆成可独立验证的小改动，优先复用现有组件、服务与工具。".into(),
            "补齐错误路径、边界输入、兼容性与回归验证，不顺手扩大重构范围。".into(),
            "完成后逐条对应需求给出改动位置与验证证据。".into(),
        ]);
        requirements_en.extend([
            "Read the relevant implementation, rules, and callers; clarify inputs, outputs, and existing contracts that must not break.".into(),
            "Split the work into independently verifiable changes and reuse existing components, services, and utilities.".into(),
            "Cover error paths, boundaries, compatibility, and regressions without opportunistic refactoring.".into(),
            "Map each requirement to the changed location and verification evidence when finished.".into(),
        ]);
    }
    requirements_zh.truncate(bullet_limit);
    requirements_en.truncate(bullet_limit);
    if !skills.is_empty() {
        let skill_lines_zh = skills
            .iter()
            .map(|skill| format!("{}：{}", skill.name, skill.instruction.trim()))
            .collect::<Vec<_>>();
        let skill_lines_en = skill_lines_zh.clone();
        if zh {
            requirements_zh.push(format!("按顺序应用丹方补充：{}", skill_lines_zh.join("；")));
        } else {
            requirements_en.push(format!("Apply recipes in order: {}", skill_lines_en.join("; ")));
        }
    }

    let cited_paths = citations
        .iter()
        .take(6)
        .map(|citation| format!("`{}`", citation.relative_path))
        .collect::<Vec<_>>();
    let constraints_zh = if cited_paths.is_empty() {
        "不得凭空猜测文件路径；先从真实目录和入口文件定位范围，再开始修改。".to_string()
    } else {
        format!(
            "优先只修改与需求直接相关的文件：{}；如需扩大范围，先说明原因并征得同意。",
            cited_paths.join("、")
        )
    };
    let constraints_en = if cited_paths.is_empty() {
        "Do not invent file paths. Locate the real scope from the directory and entry files before editing.".to_string()
    } else {
        format!(
            "Limit changes to directly relevant files: {}; explain and confirm before expanding scope.",
            cited_paths.join(", ")
        )
    };
    let mut constraints_zh_lines = vec![
        constraints_zh,
        "不要读取、输出或提交 .env、密钥、Token、密码；不得把真实凭据写入提示词、日志或历史。".into(),
        "不执行未获明确确认的命令；不自动发送回车或提交代码。".into(),
        "除非需求明确要求并说明理由，否则不新增运行时依赖，不改动无关模块、路由和全局配置。".into(),
    ];
    let mut constraints_en_lines = vec![
        constraints_en,
        "Never read, output, or commit .env files, keys, tokens, or passwords; keep credentials out of prompts, logs, and history.".into(),
        "Do not run unconfirmed commands, auto-send Enter, or commit code.".into(),
        "Do not add runtime dependencies or change unrelated modules, routes, and global configuration without explicit justification.".into(),
    ];
    if heat == "quick" {
        constraints_zh_lines.truncate(3);
        constraints_en_lines.truncate(3);
    }

    let mut acceptance_zh = vec![
        if context.commands.test.is_empty() {
            "- [ ] 运行仓库可用的测试命令，并附退出码与原始输出；若仓库没有测试，说明实际使用的替代验证。".into()
        } else {
            format!("- [ ] 运行 `{}`，附退出码、通过/失败统计与原始输出。", context.commands.test)
        },
        if context.commands.build.is_empty() {
            "- [ ] 运行仓库可用的构建/检查命令，确认没有新增错误或警告。".into()
        } else {
            format!("- [ ] 运行 `{}`，确认没有新增错误或警告。", context.commands.build)
        },
    ];
    let mut acceptance_en = vec![
        if context.commands.test.is_empty() {
            "- [ ] Run the available test command and attach the exit code and raw output; if no suite exists, state the concrete alternative check.".into()
        } else {
            format!("- [ ] Run `{}` and attach the exit code, pass/fail counts, and raw output.", context.commands.test)
        },
        if context.commands.build.is_empty() {
            "- [ ] Run the available build/check command and confirm no new errors or warnings.".into()
        } else {
            format!("- [ ] Run `{}` and confirm no new errors or warnings.", context.commands.build)
        },
    ];
    if is_ui {
        acceptance_zh.push("- [ ] 在目标宽度的桌面与窄屏视口验证无横向溢出、内容遮挡或不可用焦点；附截图或录屏。".into());
        acceptance_en.push("- [ ] Verify desktop and narrow viewports for overflow, clipping, and usable focus; attach screenshots or a recording.".into());
    } else if is_bug {
        acceptance_zh.push("- [ ] 按原始步骤复现，确认旧错误消失且相邻场景没有回归；附复现与修复后输出。".into());
        acceptance_en.push("- [ ] Re-run the original steps, confirm the old failure is gone, and check adjacent scenarios; attach before/after output.".into());
    } else if is_api {
        acceptance_zh.push("- [ ] 覆盖成功、失败和至少一个边界请求；附请求、响应与状态码证据，确认没有凭据泄露。".into());
        acceptance_en.push("- [ ] Cover success, failure, and at least one boundary request; attach request/response/status evidence and confirm no credential leakage.".into());
    } else {
        acceptance_zh.push("- [ ] 逐条对照需求检查改动范围、错误路径与兼容性，附截图、输出或录屏等实证。".into());
        acceptance_en.push("- [ ] Check scope, error paths, and compatibility against every requirement with screenshots, output, or recordings.".into());
    }
    acceptance_zh.push("- [ ] 列出真实改动文件、尚未验证项及复现命令；不接受仅口头声称“已完成”。".into());
    acceptance_en.push("- [ ] List changed files, unverified items, and reproduction commands; a verbal completion claim is not enough.".into());
    if heat == "quick" {
        acceptance_zh.truncate(3);
        acceptance_en.truncate(3);
    }

    let workflow_zh = vec![
        "先复述你对目标、范围和不可破坏契约的理解，再开始改动。".into(),
        "信息不足时每次只问一个最关键的问题；能从代码中确认的事实不反问。".into(),
        "先读目标文件和项目规则，再做小而准的改动，避免顺手重构。".into(),
        "完成后按验收项逐条报告：改了什么、运行了什么命令、看到什么输出、还有什么未验证。".into(),
    ];
    let workflow_en = vec![
        "Restate your understanding of the goal, scope, and contracts that must not break before editing.".into(),
        "If information is missing, ask one critical question at a time; do not ask for facts that can be verified in code.".into(),
        "Read the target files and project rules first, then make small, precise changes without opportunistic refactoring.".into(),
        "Report each acceptance item: what changed, which command ran, what output was observed, and what remains unverified.".into(),
    ];

    let bodies = if zh {
        [
            goal,
            background_zh.join("\n"),
            numbered(&requirements_zh),
            bullet_lines(&constraints_zh_lines),
            acceptance_zh.join("\n"),
            bullet_lines(&workflow_zh),
        ]
    } else {
        [
            goal,
            background_en.join("\n"),
            numbered(&requirements_en),
            bullet_lines(&constraints_en_lines),
            acceptance_en.join("\n"),
            bullet_lines(&workflow_en),
        ]
    };

    SectionKey::ALL
        .iter()
        .zip(bodies)
        .map(|(key, body)| PromptSectionValue {
            key: key.as_str().to_string(),
            title: if zh {
                key.title_zh().to_string()
            } else {
                key.title_en().to_string()
            },
            body,
            locked: request.locked_sections.iter().any(|value| value == key.as_str()),
        })
        .collect()
}

fn numbered(lines: &[String]) -> String {
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| format!("{}. {line}", index + 1))
        .collect::<Vec<_>>()
        .join("\n")
}

fn bullet_lines(lines: &[String]) -> String {
    lines
        .iter()
        .map(|line| format!("- {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn apply_locked_sections(
    sections: &mut [PromptSectionValue],
    request: &GenerateRequest,
    locked: &BTreeSet<SectionKey>,
) {
    for section in sections {
        let Some(key) = SectionKey::from_str(&section.key) else {
            continue;
        };
        if !locked.contains(&key) {
            continue;
        }
        section.locked = true;
        if let Some(body) = request.edited_sections.get(section.key.as_str()) {
            if !body.trim().is_empty() {
                section.body = body.clone();
            }
        }
    }
}

fn set_titles(sections: &mut [PromptSectionValue], language: &str) {
    for section in sections {
        if let Some(key) = SectionKey::from_str(&section.key) {
            section.title = if language == "zh" {
                key.title_zh().to_string()
            } else {
                key.title_en().to_string()
            };
        }
    }
}

pub fn fill_missing_sections(
    sections: &mut [PromptSectionValue],
    context: &ProjectContextCard,
    citations: &[Citation],
    language: &str,
    locked: &BTreeSet<SectionKey>,
) -> Vec<String> {
    let zh = language == "zh";
    let mut notes = Vec::new();

    if let Some(goal) = mutable_section(sections, SectionKey::Goal)
        && !locked.contains(&SectionKey::Goal)
        && !contains_any(&goal.body.to_lowercase(), &["可验证", "verifiable", "可复现"])
    {
        goal.body.push_str(if zh {
            " 完成状态必须可复现并附实证。"
        } else {
            " Completion must be reproducible and evidenced."
        });
        notes.push(if zh { "补充了目标的实证要求".into() } else { "Added evidence to the goal".into() });
    }

    if let Some(background) = mutable_section(sections, SectionKey::Background)
        && !locked.contains(&SectionKey::Background)
    {
        if citations.is_empty()
            && !background.body.contains("未命中")
            && !background.body.to_lowercase().contains("no directly relevant")
        {
            background.body.push_str(if zh {
                "\n关键词检索未命中直接相关文件，需先从真实目录和入口文件定位范围。"
            } else {
                "\nKeyword retrieval found no directly relevant file; locate the scope from the real tree and entry files first."
            });
            notes.push(if zh { "补充了上下文缺口说明".into() } else { "Noted the context gap".into() });
        }
        if context.rules.is_empty()
            && !background.body.contains("尚无专门规则")
            && !background.body.contains("No dedicated rule")
        {
            background.body.push_str(if zh {
                "\n当前未发现专门规则文件，以仓库现有代码风格和测试为准。"
            } else {
                "\nNo dedicated rule file was found; follow the repository's existing style and tests."
            });
            notes.push(if zh { "补充了规则缺失时的依据".into() } else { "Noted the fallback for missing rules".into() });
        }
    }

    if let Some(constraints) = mutable_section(sections, SectionKey::Constraints)
        && !locked.contains(&SectionKey::Constraints)
    {
        if !constraints.body.contains("确认") && !constraints.body.to_lowercase().contains("confirm") {
            constraints.body.push_str(if zh {
                "\n- 任何执行命令、扩大范围或新增依赖前，先说明并取得明确确认。"
            } else {
                "\n- Explain and obtain explicit confirmation before running commands, expanding scope, or adding dependencies."
            });
            notes.push(if zh { "补充了显式确认边界".into() } else { "Added explicit confirmation boundaries".into() });
        }
        if !constraints.body.contains("兼容") && !constraints.body.to_lowercase().contains("compatib") {
            constraints.body.push_str(if zh {
                "\n- 保持现有公共接口、数据格式和相邻模块行为兼容。"
            } else {
                "\n- Preserve compatibility with public interfaces, data formats, and adjacent modules."
            });
            notes.push(if zh { "补充了兼容性边界".into() } else { "Added compatibility boundaries".into() });
        }
    }

    if let Some(acceptance) = mutable_section(sections, SectionKey::Acceptance)
        && !locked.contains(&SectionKey::Acceptance)
    {
        if !acceptance.body.contains("- [ ]") {
            acceptance.body.push_str(if zh {
                "\n- [ ] 附可复现命令、退出码和原始输出。"
            } else {
                "\n- [ ] Attach reproducible commands, exit codes, and raw output."
            });
            notes.push(if zh { "补充了可勾选验收项".into() } else { "Added checklist evidence".into() });
        }
        if !acceptance.body.to_lowercase().contains("截图")
            && !acceptance.body.to_lowercase().contains("screenshot")
            && !acceptance.body.contains("输出")
        {
            acceptance.body.push_str(if zh {
                "\n- [ ] 附截图、录屏或命令输出，口头完成不算验收。"
            } else {
                "\n- [ ] Attach a screenshot, recording, or command output; verbal completion is not acceptance."
            });
            notes.push(if zh { "补充了验收证据".into() } else { "Added acceptance evidence".into() });
        }
    }

    if let Some(workflow) = mutable_section(sections, SectionKey::Workflow)
        && !locked.contains(&SectionKey::Workflow)
        && workflow.body.chars().count() < 48
    {
        workflow.body.push_str(if zh {
            "\n- 先复述理解；信息不足时每次只问一个关键问题；改动小而准；完成后逐项验证。"
        } else {
            "\n- Restate first; ask one critical question at a time; keep changes small; verify every item."
        });
        notes.push(if zh { "补充了工作方式".into() } else { "Added the working agreement".into() });
    }

    notes
}

pub fn complete_existing_sections(
    sections: &mut [PromptSectionValue],
    context: &ProjectContextCard,
    citations: &[Citation],
    language: &str,
    locked: &BTreeSet<SectionKey>,
) -> Vec<String> {
    fill_missing_sections(sections, context, citations, language, locked)
}

fn mutable_section(
    sections: &mut [PromptSectionValue],
    key: SectionKey,
) -> Option<&mut PromptSectionValue> {
    sections
        .iter_mut()
        .find(|section| section.key == key.as_str())
}

pub fn render_prompt(sections: &[PromptSectionValue]) -> String {
    sections
        .iter()
        .enumerate()
        .map(|(index, section)| format!("## {}. {}\n\n{}", index + 1, section.title, section.body.trim()))
        .collect::<Vec<_>>()
        .join("\n\n")
        + "\n"
}

fn collect_redaction_notices(citations: &[Citation]) -> Vec<RedactionNotice> {
    let mut notices = Vec::new();
    for citation in citations {
        for (offset, line) in citation.excerpt.lines().enumerate() {
            for (placeholder, kind) in [
                (SECRET_PLACEHOLDER, "secret"),
                ("«REDACTED:ENV»", "env"),
                (PRIVATE_KEY_PLACEHOLDER, "private_key"),
                (URL_CREDENTIAL_PLACEHOLDER, "url_credential"),
            ] {
                if line.contains(placeholder) {
                    notices.push(RedactionNotice {
                        relative_path: citation.relative_path.clone(),
                        line: citation.start_line + offset,
                        kind: kind.to_string(),
                        placeholder: placeholder.to_string(),
                    });
                }
            }
        }
    }
    notices.sort_by(|left, right| {
        left.relative_path
            .cmp(&right.relative_path)
            .then(left.line.cmp(&right.line))
            .then(left.kind.cmp(&right.kind))
    });
    notices.dedup();
    notices
}

fn contains_cjk(value: &str) -> bool {
    value
        .chars()
        .any(|character| ('\u{4e00}'..='\u{9fff}').contains(&character))
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

pub fn enforce_six_sections(
    raw_model_output: &str,
    fallback: &[PromptSectionValue],
) -> (Vec<PromptSectionValue>, bool) {
    let mut parsed: BTreeMap<String, String> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in raw_model_output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("## ") {
            let heading = rest
                .split_once(". ")
                .map(|(_, value)| value)
                .unwrap_or(rest)
                .trim()
                .to_lowercase();
            let key = if heading.contains("目标") || heading.starts_with("goal") {
                Some("goal")
            } else if heading.contains("背景") || heading.starts_with("background") {
                Some("background")
            } else if heading.contains("具体要求") || heading.starts_with("requirements") {
                Some("requirements")
            } else if heading.contains("约束") || heading.starts_with("constraints") {
                Some("constraints")
            } else if heading.contains("验收") || heading.starts_with("acceptance") {
                Some("acceptance")
            } else if heading.contains("工作方式") || heading.starts_with("working") {
                Some("workflow")
            } else {
                None
            };
            current = key.map(ToString::to_string);
            if let Some(key) = &current {
                parsed.entry(key.clone()).or_default();
            }
            continue;
        }
        if let Some(key) = &current {
            let entry = parsed.entry(key.clone()).or_default();
            if !entry.is_empty() {
                entry.push('\n');
            }
            entry.push_str(line);
        }
    }

    let mut repaired = false;
    let mut sections = fallback.to_vec();
    for section in &mut sections {
        let candidate = parsed
            .get(&section.key)
            .map(|body| body.trim())
            .filter(|body| !body.is_empty());
        if section.locked {
            continue;
        }
        if let Some(candidate) = candidate {
            section.body = candidate.to_string();
        } else {
            repaired = true;
        }
    }
    (sections, repaired)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ProjectCommands, RuleSummary, ScanStats, TechStack};
    use std::collections::BTreeMap;

    fn fixture() -> (ProjectContextCard, Vec<IndexedFile>) {
        let mut context = ProjectContextCard::empty("/workspace/shop-web");
        context.tech_stack = TechStack {
            language: "TypeScript".into(),
            framework: "React".into(),
            versions: BTreeMap::from([("react".into(), "^19.0.0".into()), ("vite".into(), "^7.0.0".into())]),
            package_manager: "pnpm".into(),
        };
        context.commands = ProjectCommands {
            install: "pnpm install".into(),
            dev: "pnpm dev".into(),
            build: "pnpm build".into(),
            test: "pnpm test".into(),
            lint: "pnpm lint".into(),
        };
        context.rules = vec![RuleSummary {
            file: "AGENTS.md".into(),
            summary: "Keep changes small.".into(),
        }];
        context.git_status.branch = "main".into();
        context.scan_stats = ScanStats::default();

        let file = IndexedFile {
            absolute_path: "/workspace/shop-web/src/pages/Login/LoginPage.tsx".into(),
            relative_path: "src/pages/Login/LoginPage.tsx".into(),
            size_bytes: 120,
            mtime_ns: 1,
            sha256: "abc".into(),
            language: "TypeScript".into(),
            safe_excerpt: "export function LoginPage() {\n  return <form className=\"login\">Login</form>;\n}".into(),
            symbols: vec![crate::models::SymbolRef {
                name: "LoginPage".into(),
                kind: "function".into(),
                file: "src/pages/Login/LoginPage.tsx".into(),
                line: 1,
            }],
        };
        (context, vec![file])
    }

    #[test]
    fn retrieves_login_file_for_chinese_request() {
        let (_, files) = fixture();
        let citations = retrieve_files(&files, "美化登录页", 8);
        assert_eq!(citations[0].relative_path, "src/pages/Login/LoginPage.tsx");
        assert_eq!(citations[0].symbol.as_deref(), Some("LoginPage"));
    }

    #[test]
    fn offline_prompt_has_six_ordered_sections_and_real_citation() {
        let (context, files) = fixture();
        let request = GenerateRequest {
            original_request: "美化登录页".into(),
            project_path: context.project_path.clone(),
            heat: "standard".into(),
            skill_ids: vec![],
            excluded_skill_ids: vec![],
            provider_id: None,
            top_k: 8,
            locked_sections: vec![],
            edited_sections: BTreeMap::new(),
        };
        let result = generate_offline(&request, &context, &files, &[]);
        let keys = result
            .sections
            .iter()
            .map(|section| section.key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(keys, vec!["goal", "background", "requirements", "constraints", "acceptance", "workflow"]);
        assert!(result.prompt.contains("React / TypeScript"));
        assert!(result.prompt.contains("src/pages/Login/LoginPage.tsx:1-3"));
        assert!(result.prompt.contains("pnpm test"));
        assert_eq!(result.score.total, result.score.goal_clarity + result.score.context_sufficiency + result.score.constraint_completeness + result.score.acceptance_testability);
        assert!(result.score.total >= 32);
        assert_eq!(result.usage.kind, "offline");
        assert_eq!(result.usage.input_tokens, 0);
    }

    #[test]
    fn locked_section_text_is_never_overwritten() {
        let (context, files) = fixture();
        let request = GenerateRequest {
            original_request: "美化登录页".into(),
            project_path: context.project_path.clone(),
            heat: "deep".into(),
            skill_ids: vec![],
            excluded_skill_ids: vec![],
            provider_id: None,
            top_k: 8,
            locked_sections: vec!["goal".into()],
            edited_sections: BTreeMap::from([("goal".into(), "保留我的目标原文".into())]),
        };
        let result = generate_offline(&request, &context, &files, &[]);
        assert_eq!(result.sections[0].body, "保留我的目标原文");
        assert!(result.sections[0].locked);
        assert!(result.prompt.contains("保留我的目标原文"));
    }

    #[test]
    fn model_output_repair_preserves_six_sections() {
        let (context, files) = fixture();
        let request = GenerateRequest {
            original_request: "美化登录页".into(),
            project_path: context.project_path.clone(),
            heat: "standard".into(),
            skill_ids: vec![],
            excluded_skill_ids: vec![],
            provider_id: None,
            top_k: 8,
            locked_sections: vec![],
            edited_sections: BTreeMap::new(),
        };
        let fallback = generate_offline(&request, &context, &files, &[]);
        let raw = "## 1. 目标\n\n只返回这一段\n\n## 2. 背景与现状\n\n真实项目";
        let (sections, repaired) = enforce_six_sections(raw, &fallback.sections);
        assert!(repaired);
        assert_eq!(sections.len(), 6);
        assert_eq!(sections[0].body, "只返回这一段");
        assert_eq!(sections[3].body, fallback.sections[3].body);
    }
}
