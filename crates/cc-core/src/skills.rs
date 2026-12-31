use sha2::{Digest, Sha256};

use crate::models::SkillRecord;

fn skill(
    id: &str,
    name: &str,
    description: &str,
    triggers: &[&str],
    scenarios: &[&str],
    instruction: &str,
    source: &str,
    license: &str,
    priority: i64,
) -> SkillRecord {
    let content_hash = hash_skill(id, instruction);
    SkillRecord {
        id: id.to_string(),
        name: name.to_string(),
        description: description.to_string(),
        triggers: triggers.iter().map(|value| (*value).to_string()).collect(),
        scenarios: scenarios.iter().map(|value| (*value).to_string()).collect(),
        instruction: instruction.to_string(),
        source: source.to_string(),
        source_revision: None,
        license: license.to_string(),
        version: "1.0.0".to_string(),
        enabled: true,
        priority,
        builtin: true,
        content_hash,
    }
}

pub fn hash_skill(id: &str, instruction: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(id.as_bytes());
    hasher.update([0]);
    hasher.update(instruction.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn builtin_skills() -> Vec<SkillRecord> {
    vec![
        skill(
            "builtin-pstack",
            "土豆姐 pstack",
            "默认主丹方：做深不做大，先把问题重述清楚，再一次只问一个关键问题。",
            &["默认", "需求", "改一下", "实现", "开发"],
            &["通用编程", "需求澄清"],
            "把问题做深而不是把范围做大；先用更准确的专家词汇重述问题；先用自己的话复述目标并对齐；信息不足时每次只问一个关键问题；验收必须给出可复现的证据。",
            "Lauren Tan (@poteto), cursor/plugins",
            "MIT",
            10,
        ),
        skill(
            "builtin-matt-pocock",
            "Matt Pocock 工程丹方",
            "用质询、测试驱动和领域建模把模糊需求变成可验证的小步。",
            &["测试", "类型", "领域", "建模", "拆票", "重构"],
            &["测试驱动", "领域建模", "规格拆分"],
            "先质询隐藏假设和未定义术语；先写会失败的测试再实现；用领域语言命名；把大工作拆成可独立验收的票据；每一小步都保持可运行。",
            "mattpocock/skills",
            "MIT",
            20,
        ),
        skill(
            "builtin-superpowers",
            "Superpowers 排障丹方",
            "系统化脑暴、计划、排错和完成前验证。",
            &["报错", "错误", "bug", "计划", "排错", "验证"],
            &["系统排错", "实施计划", "完成前验证"],
            "先头脑风暴并明确约束；把计划写成可执行小步；排错时先复现、读原始错误、提出假设并一次只改一个变量；完成前必须运行验证并核对证据。",
            "obra/superpowers",
            "MIT",
            25,
        ),
        skill(
            "builtin-karpathy",
            "Karpathy 四原则",
            "先想后写、简单优先、外科手术式改动、目标驱动执行。",
            &["实现", "优化", "重构", "最小改动", "目标"],
            &["通用编程", "实现约束"],
            "编码前先想清楚输入、输出、边界与风险；优先最简单可行方案；只做与目标直接相关的外科手术式改动；用可验证目标驱动实现，不堆无关抽象。",
            "multica-ai/andrej-karpathy-skills (methodology summary)",
            "Upstream license not stated in source brief; independently summarized principles",
            30,
        ),
        skill(
            "builtin-ui-taste",
            "UI 审美丹方",
            "页面美化时注入层级、留白、字体、动效克制和响应式约束。",
            &["美化", "样式", "页面", "界面", "布局", "视觉", "ui", "css"],
            &["前端视觉", "页面美化"],
            "先建立信息层级再装饰；留白服务分组而不是填空；字体不超过清晰的少数层级；颜色有语义且对比度达标；动效克制并尊重 prefers-reduced-motion；同时检查桌面与窄屏、键盘焦点和加载/错误/空状态。",
            "Community methodology summary: taste-skill, impeccable, ui-ux-pro-max ideas",
            "Upstream licenses apply; original summary only",
            35,
        ),
        skill(
            "builtin-review-qa",
            "代码审查与 QA 丹方",
            "把安全红线、边界条件和验证证据前置。",
            &["审查", "review", "qa", "安全", "测试", "验收"],
            &["代码审查", "质量保障"],
            "逐项检查空值、空集合、零值、负数、超长输入和并发重入；所有可失败调用必须有明确处理；资源必须释放；输入校验、参数化查询、输出编码和逐资源授权不可省略；验收必须有命令输出或可复现证据。",
            "Methodology summary inspired by gstack and ECC review workflows",
            "Upstream licenses apply; original summary only",
            40,
        ),
        skill(
            "builtin-spec-driven",
            "规格驱动丹方",
            "大需求先规格、再计划、再任务。",
            &["大型需求", "从零", "架构", "规格", "计划", "里程碑"],
            &["规格驱动", "大型需求"],
            "先写清问题、用户、范围外事项和验收；把规格拆成技术计划；把计划拆成可独立完成和验证的任务；每项任务写清文件范围、验证命令和完成条件，未验证不得标为完成。",
            "github/spec-kit (methodology summary)",
            "MIT (upstream methodology)",
            45,
        ),
        skill(
            "builtin-debug",
            "排错丹方",
            "贴报错时强制走复现、定位、最小修复、回归验证。",
            &["报错", "错误", "异常", "崩溃", "bug", "error", "修复"],
            &["故障排查", "报错修复"],
            "复现优先于猜测：保留原始错误、步骤、环境和退出码；从调用链和最近改动定位根因；一次只改一个变量；最小修复后先跑最窄回归，再覆盖相邻契约；不能复现时先解决复现问题。",
            "CodeCauldron original",
            "MIT",
            50,
        ),
        skill(
            "builtin-refactor",
            "重构丹方",
            "以可逆小步降低复杂度，不改变外部行为。",
            &["重构", "拆分", "解耦", "清理", "重复代码"],
            &["代码重构"],
            "先写清当前痛点和目标结构；保持外部契约不变；按可逆小步迁移并持续运行测试；每一步只处理一个关注点；删除死代码前确认没有动态引用；避免顺手改变功能。",
            "CodeCauldron original",
            "MIT",
            55,
        ),
        skill(
            "builtin-performance",
            "性能丹方",
            "先测量再优化，用基线、瓶颈和回归证明收益。",
            &["性能", "慢", "卡顿", "耗时", "内存", "优化"],
            &["性能优化"],
            "先建立可重复的基线并记录环境；定位真实瓶颈前不优化；优先减少算法复杂度、I/O 和分配；记录优化前后的同一指标；不得以正确性或可维护性换取未经证实的收益。",
            "CodeCauldron original",
            "MIT",
            56,
        ),
        skill(
            "builtin-security",
            "安全丹方",
            "先建模信任边界，再验证输入、授权、输出和密钥。",
            &["安全", "权限", "越权", "注入", "漏洞", "密钥"],
            &["应用安全"],
            "先画清入口、信任边界和敏感资产；所有输入按不可信处理；授权必须在每个资源上执行；查询参数化、输出编码、密钥只进安全存储；修复时给出可复现验证和未覆盖风险，不输出真实凭据。",
            "CodeCauldron original",
            "MIT",
            57,
        ),
        skill(
            "builtin-testing",
            "测试丹方",
            "覆盖分支和边界，测试名称表达断言。",
            &["测试", "覆盖率", "用例", "单元测试", "集成测试"],
            &["测试策略"],
            "单元测试覆盖纯逻辑和边界且不依赖网络与时钟；集成测试使用临时存储和固定时钟；端到端只保留关键路径；测试名说明断言，失败信息说清原因；按分支而非行数判断覆盖。",
            "CodeCauldron original",
            "MIT",
            58,
        ),
        skill(
            "builtin-docs",
            "文档丹方",
            "文档写清是什么、怎么用、如何验证和边界。",
            &["文档", "readme", "说明", "教程"],
            &["技术文档"],
            "README 必须说明产品是什么、如何安装、如何运行、如何验证和边界；接口文档写参数类型与范围、响应、错误码、幂等和限流；示例必须可运行；未验证内容明确标注。",
            "CodeCauldron original",
            "MIT",
            59,
        ),
        skill(
            "builtin-api",
            "接口丹方",
            "先冻结契约，再实现兼容的输入、输出与错误模型。",
            &["接口", "api", "endpoint", "路由", "请求", "响应"],
            &["接口开发"],
            "先确认调用方、鉴权、字段类型和错误模型；输入校验与输出编码成对出现；保持状态码和错误结构兼容；覆盖成功、失败、边界和重放/幂等；提供请求响应样例，不记录任何凭据。",
            "CodeCauldron original",
            "MIT",
            22,
        ),
    ]
}

fn intent_terms(request: &str) -> Vec<&'static str> {
    let lower = request.to_lowercase();
    const GROUPS: &[(&[&str], &[&str])] = &[
        (
            &["接口", "请求", "响应", "状态码", "后端", "api", "endpoint", "500", "404"],
            &["接口", "api", "endpoint", "请求", "响应", "后端"],
        ),
        (
            &["美化", "样式", "页面", "界面", "登录页", "登录", "布局", "视觉", "排版", "ui", "css"],
            &["美化", "界面", "样式", "页面", "登录", "视觉", "ui", "css", "设计"],
        ),
        (
            &["生图", "图片", "海报", "视频", "图像", "插画", "绘图"],
            &["生图", "图片", "图像", "视频", "海报"],
        ),
        (
            &["报错", "错误", "异常", "崩溃", "bug", "error", "修复", "失败", "不生效"],
            &["报错", "错误", "异常", "崩溃", "bug", "error", "修复", "排错"],
        ),
        (
            &["测试", "用例", "单测", "覆盖率"],
            &["测试", "用例", "单元测试", "testing"],
        ),
        (
            &["数据库", "sql", "表结构", "慢查询", "索引"],
            &["数据库", "sql", "查询", "database"],
        ),
        (
            &["性能", "很慢", "卡顿", "耗时", "内存"],
            &["性能", "慢", "优化", "内存"],
        ),
        (
            &["安全", "漏洞", "越权", "注入", "权限"],
            &["安全", "漏洞", "越权", "注入", "权限"],
        ),
        (
            &["文档", "readme", "说明"],
            &["文档", "readme", "docs"],
        ),
        (
            &["重构", "拆分", "解耦"],
            &["重构", "拆分", "解耦", "refactor"],
        ),
        (
            &["营销", "文案", "seo", "小红书"],
            &["营销", "文案", "seo", "marketing"],
        ),
    ];
    let mut terms = Vec::new();
    for (keywords, expansions) in GROUPS {
        if keywords.iter().any(|keyword| lower.contains(keyword)) {
            for expansion in *expansions {
                if !terms.contains(expansion) {
                    terms.push(*expansion);
                }
            }
        }
    }
    terms
}

pub fn matched_skills(request: &str, skills: &[SkillRecord]) -> Vec<SkillRecord> {
    let lower = request.to_lowercase();
    let expansions = intent_terms(request);
    let expansion_text = expansions.join(" ");
    let mut scored: Vec<(i64, &SkillRecord)> = skills
        .iter()
        .filter(|skill| skill.enabled && skill.id != "builtin-pstack")
        .filter_map(|skill| {
            let mut score = 0i64;
            let mut matched_trigger = false;
            for trigger in &skill.triggers {
                let trigger = trigger.trim().to_lowercase();
                if trigger.is_empty() {
                    continue;
                }
                if lower.contains(&trigger) {
                    score += 3;
                    matched_trigger = true;
                } else if expansion_text.contains(&trigger) {
                    matched_trigger = true;
                }
            }
            if !matched_trigger {
                return None;
            }
            if score == 0 {
                score = 1;
            }
            if score > 0 { Some((score, skill)) } else { None }
        })
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.priority.cmp(&right.1.priority))
            .then_with(|| left.1.id.cmp(&right.1.id))
    });
    scored.into_iter().map(|(_, skill)| skill.clone()).collect()
}

pub fn resolve_skills(
    request: &str,
    manual_ids: &[String],
    skills: &[SkillRecord],
) -> (Vec<SkillRecord>, Vec<String>) {
    let mut selected = Vec::new();
    let mut notes = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    let mut manual = manual_ids
        .iter()
        .filter_map(|id| skills.iter().find(|skill| &skill.id == id))
        .filter(|skill| skill.enabled)
        .collect::<Vec<_>>();
    manual.sort_by_key(|skill| (skill.priority, skill.id.clone()));
    for skill in manual {
        if seen.insert(skill.id.clone()) {
            selected.push(skill.clone());
        }
    }

    for skill in matched_skills(request, skills) {
        if seen.insert(skill.id.clone()) {
            selected.push(skill);
        }
    }

    if !seen.contains("builtin-pstack")
        && let Some(default_skill) = skills
            .iter()
            .find(|skill| skill.id == "builtin-pstack" && skill.enabled)
    {
        selected.push(default_skill.clone());
        seen.insert(default_skill.id.clone());
    }

    if let Some(index) = manual_ids
        .iter()
        .position(|id| skills.iter().all(|skill| &skill.id != id))
    {
        notes.push(format!("未找到手动选择的丹方：{}", manual_ids[index]));
    }

    (selected, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_cover_required_categories_and_have_provenance() {
        let skills = builtin_skills();
        assert!(skills.len() >= 14);
        let ids = skills.iter().map(|skill| skill.id.as_str()).collect::<std::collections::BTreeSet<_>>();
        for required in [
            "builtin-pstack",
            "builtin-matt-pocock",
            "builtin-superpowers",
            "builtin-karpathy",
            "builtin-ui-taste",
            "builtin-review-qa",
            "builtin-spec-driven",
            "builtin-debug",
            "builtin-refactor",
            "builtin-performance",
            "builtin-security",
            "builtin-testing",
            "builtin-docs",
            "builtin-api",
        ] {
            assert!(ids.contains(required), "missing {required}");
        }
        for skill in &skills {
            assert!(!skill.instruction.trim().is_empty());
            assert!(!skill.source.trim().is_empty());
            assert!(!skill.license.trim().is_empty());
            assert_eq!(skill.content_hash.len(), 64);
        }
    }

    #[test]
    fn matched_skill_is_preferred_over_default_while_pstack_stays_available() {
        let skills = builtin_skills();
        let (selected, _) = resolve_skills("美化登录页", &[], &skills);
        assert_eq!(selected[0].id, "builtin-ui-taste");
        assert!(selected.iter().any(|skill| skill.id == "builtin-pstack"));
        assert_eq!(selected.last().expect("default recipe").id, "builtin-pstack");

        let (selected, _) = resolve_skills("这个接口老报错，修一下", &[], &skills);
        let ids: Vec<&str> = selected.iter().map(|skill| skill.id.as_str()).collect();
        assert_eq!(ids[0], "builtin-api", "selected: {ids:?}");
        assert!(ids.contains(&"builtin-debug"), "selected: {ids:?}");
        assert_eq!(ids[ids.len() - 1], "builtin-pstack");

        let (selected, _) = resolve_skills("美化登录页", &["builtin-review-qa".into()], &skills);
        assert_eq!(selected[0].id, "builtin-review-qa");
        assert!(selected.iter().any(|skill| skill.id == "builtin-ui-taste"));
        assert!(selected.iter().any(|skill| skill.id == "builtin-pstack"));
    }

    #[test]
    fn english_intent_terms_match_default_recipes_without_pstack_noise() {
        let skills = builtin_skills();
        let matched = matched_skills("fix the broken API endpoint error", &skills);
        assert!(matched.iter().any(|skill| skill.id == "builtin-api"));
        assert!(matched.iter().any(|skill| skill.id == "builtin-debug"));
        assert!(!matched.iter().any(|skill| skill.id == "builtin-pstack"));

        let matched = matched_skills("美化登录页", &skills);
        assert_eq!(matched.first().map(|skill| skill.id.as_str()), Some("builtin-ui-taste"));
    }

    #[test]
    fn imported_skill_triggers_can_win_automatically() {
        let mut skills = builtin_skills();
        let mut imported = skills[0].clone();
        imported.id = "local-api-check".into();
        imported.name = "接口排查".into();
        imported.triggers = vec!["接口".into(), "api".into()];
        imported.priority = 5;
        imported.builtin = false;
        skills.push(imported);

        let (selected, _) = resolve_skills("这个接口返回 500", &[], &skills);
        assert_eq!(selected[0].id, "local-api-check");
    }
}
