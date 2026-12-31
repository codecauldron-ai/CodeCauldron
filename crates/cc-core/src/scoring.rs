use crate::models::{Citation, ProjectContextCard, PromptSectionValue, QualityScore};

const ACTION_WORDS: &[&str] = &[
    "实现", "修复", "优化", "重构", "添加", "新增", "删除", "更新", "改造", "重做", "美化",
    "提升", "接入", "调整", "补齐", "完善", "implement", "fix", "add", "update", "refactor",
    "improve", "remove", "build", "redesign", "migrate",
];
const CONSTRAINT_WORDS: &[&str] = &[
    "不", "禁止", "仅", "只", "保留", "兼容", "不得", "不要", "must", "do not", "only",
    "preserve", "without", "keep",
];
const EVIDENCE_WORDS: &[&str] = &[
    "测试", "命令", "输出", "截图", "录屏", "复现", "日志", "构建", "test", "command", "output",
    "screenshot", "recording", "reproduce", "build", "exit code",
];

pub fn score_prompt(
    sections: &[PromptSectionValue],
    context: &ProjectContextCard,
    citations: &[Citation],
    original_request: &str,
) -> QualityScore {
    let body = |key: &str| {
        sections
            .iter()
            .find(|section| section.key == key)
            .map(|section| section.body.as_str())
            .unwrap_or_default()
    };
    let goal = body("goal");
    let background = body("background");
    let requirements = body("requirements");
    let constraints = body("constraints");
    let acceptance = body("acceptance");
    let workflow = body("workflow");
    let all = sections
        .iter()
        .map(|section| section.body.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let lower = all.to_lowercase();

    let mut missing = Vec::new();

    let goal_clarity = {
        let mut score = 3u8;
        if goal.chars().count() >= 18 {
            score += 2;
        }
        if contains_any(&goal.to_lowercase(), ACTION_WORDS) {
            score += 2;
        }
        if goal.chars().count() >= 32 && goal.chars().count() > original_request.chars().count() + 8 {
            score += 2;
        }
        if contains_any(&goal.to_lowercase(), &["结果", "完成", "可验证", "可复现", "result", "verifiable"]) {
            score += 1;
        }
        if score < 8 {
            missing.push("目标还缺少可验证的完成状态".to_string());
        }
        score.min(10)
    };

    let context_sufficiency = {
        let mut score = 2u8;
        if !citations.is_empty() {
            score += 3;
        }
        score += citations.len().clamp(0, 4) as u8;
        if !context.tech_stack.language.is_empty() && !context.tech_stack.language.eq_ignore_ascii_case("text") {
            score += 1;
        }
        if !context.rules.is_empty() {
            score += 1;
        }
        if citations.iter().any(|citation| background.contains(&citation.relative_path)) {
            score += 1;
        }
        if score < 8 {
            missing.push(if citations.is_empty() {
                "没有检索到真实相关文件，需要先定位项目入口".to_string()
            } else {
                "背景还没有充分引用真实路径、技术栈或项目规则".to_string()
            });
        }
        score.min(10)
    };

    let constraint_completeness = {
        let mut score = 2u8;
        if constraints.chars().count() >= 24 {
            score += 2;
        }
        if contains_any(&constraints.to_lowercase(), CONSTRAINT_WORDS) {
            score += 2;
        }
        if contains_any(
            &constraints.to_lowercase(),
            &["依赖", "接口", "路由", "主题", "范围", "dependency", "contract", "scope", "route"],
        ) {
            score += 2;
        }
        if contains_any(
            &constraints.to_lowercase(),
            &["兼容", "安全", "密钥", "命令", "确认", "compatibility", "security", "secret", "confirm"],
        ) {
            score += 1;
        }
        if !constraints.trim().is_empty() {
            score += 1;
        }
        if score < 8 {
            missing.push("约束还没有写明修改范围、依赖边界或兼容要求".to_string());
        }
        score.min(10)
    };

    let acceptance_testability = {
        let mut score = 2u8;
        if contains_any(&acceptance.to_lowercase(), EVIDENCE_WORDS) {
            score += 3;
        }
        if acceptance.contains("- [ ]") || acceptance.contains("□") {
            score += 2;
        }
        let command_hits = [
            context.commands.test.as_str(),
            context.commands.build.as_str(),
            context.commands.lint.as_str(),
            "npm ",
            "pnpm ",
            "cargo ",
            "pytest",
            "go test",
            "dotnet test",
            "mvn ",
        ]
        .into_iter()
        .filter(|command| !command.trim().is_empty())
        .filter(|command| acceptance.contains(command.trim()))
        .count();
        if command_hits > 0 {
            score += 2;
        }
        if contains_any(&acceptance.to_lowercase(), &["截图", "录屏", "screenshot", "recording", "exit code", "退出码"]) {
            score += 1;
        }
        if score < 8 {
            missing.push("验收项还缺少命令、测试输出或截图等可核验证据".to_string());
        }
        score.min(10)
    };

    let workflow_penalty = if workflow.trim().chars().count() < 24 { 1 } else { 0 };
    let goal_clarity = goal_clarity.saturating_sub(workflow_penalty);
    if workflow.trim().chars().count() < 24 {
        missing.push("工作方式需要说明复述、提问、改动范围和验证顺序".to_string());
    }
    if requirements.chars().count() < 30 {
        missing.push("具体要求过于简略，需要拆成可执行条目".to_string());
    }
    if !lower.contains("verify") && !lower.contains("验证") {
        missing.push("缺少明确的验证步骤".to_string());
    }

    let total = goal_clarity + context_sufficiency + constraint_completeness + acceptance_testability;
    QualityScore {
        goal_clarity,
        context_sufficiency,
        constraint_completeness,
        acceptance_testability,
        total,
        missing,
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

