use crate::{CcError, CcResult};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

const GITHUB_SEARCH_URL: &str = "https://api.github.com/search/repositories";
const USER_AGENT: &str = "CodeCauldron/0.3 (+https://github.com/code-cauldron)";
const FETCH_TIMEOUT: Duration = Duration::from_secs(25);
const CACHE_TTL_SECONDS: i64 = 6 * 60 * 60;
const SEARCH_CACHE_TTL_SECONDS: i64 = 30 * 60;
const REFRESH_THROTTLE_SECONDS: i64 = 45;
const MAX_MARKET_ITEMS: usize = 800;
const PER_PAGE: usize = 100;
const FETCH_CONCURRENCY: usize = 5;

const QUERY_EXPANSIONS: &[(&str, &[&str])] = &[
    ("接口", &["api", "endpoint", "backend", "rest", "graphql", "openapi"]),
    ("后端", &["api", "backend", "server", "rest", "graphql"]),
    ("前端", &["frontend", "react", "vue", "ui", "css"]),
    ("美化", &["frontend", "ui", "design", "css"]),
    ("界面", &["frontend", "ui", "design", "css"]),
    ("页面", &["frontend", "ui", "design", "css"]),
    ("代码审查", &["code review", "review"]),
    ("审查", &["review", "audit"]),
    ("测试", &["test", "testing", "qa"]),
    ("排错", &["debug", "debugging", "error"]),
    ("报错", &["debug", "debugging", "error"]),
    ("安全", &["security", "audit"]),
    ("文档", &["documentation", "docs", "readme"]),
    ("数据库", &["database", "sql"]),
    ("性能", &["performance", "optimization"]),
    ("部署", &["deploy", "devops", "docker"]),
    ("容器", &["docker", "container", "kubernetes"]),
    ("营销", &["marketing", "copywriting", "seo"]),
    ("文案", &["copywriting", "marketing", "seo"]),
    ("生图", &["image generation", "image", "poster"]),
    ("图片", &["image", "picture", "poster"]),
    ("视频", &["video", "media", "movie"]),
    ("安卓", &["android", "apk"]),
    ("科研", &["research", "science", "scientific"]),
    ("论文", &["paper", "academic", "research"]),
    ("产品", &["product", "productivity"]),
];

pub const MARKET_QUERIES: &[&str] = &[
    "topic:agent-skills",
    "topic:claude-skills",
    "topic:codex-skills",
    "topic:claude-code-skills",
    "topic:cursor-rules",
    "topic:agentic-skills",
    "skill marketplace agent in:name,description",
    "image generation skill in:name,description",
    "topic:design-skills",
    "marketing skill in:name,description",
];

pub const CATEGORIES: &[(&str, &str, &str)] = &[
    ("coding", "写代码", "Coding"),
    ("design", "UI 与设计", "Design & UI"),
    ("image_video", "生图与影音", "Image & Video"),
    ("writing_marketing", "写作与营销", "Writing & Marketing"),
    ("science_research", "科研与学术", "Science & Research"),
    ("productivity", "效率与办公", "Productivity"),
    ("data_business", "数据与商业", "Data & Business"),
    ("security_legal", "安全与合规", "Security & Legal"),
    ("other", "其他", "Other"),
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarketSkill {
    pub id: String,
    pub repo: String,
    pub name: String,
    pub url: String,
    pub description_en: String,
    pub description_zh: String,
    pub stars: u64,
    pub forks: u64,
    pub language: Option<String>,
    pub topics: Vec<String>,
    pub category: String,
    pub category_zh: String,
    pub category_en: String,
    pub access: String,
    pub license: Option<String>,
    pub updated_at: Option<String>,
    pub curated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarketCategory {
    pub key: String,
    pub label_zh: String,
    pub label_en: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarketPayload {
    pub items: Vec<MarketSkill>,
    pub fetched_at: String,
    pub scanned: usize,
    pub categories: Vec<MarketCategory>,
    pub queries: Vec<String>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub origin: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GithubRepo {
    full_name: String,
    name: String,
    html_url: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    stargazers_count: u64,
    #[serde(default)]
    forks_count: u64,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    topics: Vec<String>,
    #[serde(default)]
    license: Option<GithubLicense>,
    #[serde(default)]
    pushed_at: Option<String>,
    #[serde(default)]
    archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct GithubLicense {
    #[serde(default)]
    spdx_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GithubSearchResponse {
    #[serde(default)]
    items: Vec<GithubRepo>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SearchCache {
    entries: Vec<SearchCacheEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SearchCacheEntry {
    query: String,
    fetched_at: String,
    payload: MarketPayload,
}

struct Curated {
    repo: &'static str,
    category: &'static str,
    zh: &'static str,
    en: &'static str,
}

const CURATED: &[Curated] = &[
    Curated { repo: "morluto/rea", category: "coding", zh: "面向逆向工程与二进制分析的 Agent 技能集，从应用行为一直分析到原生二进制。", en: "Agent skills for reverse engineering: inspect app behavior down to native binaries." },
    Curated { repo: "affaan-m/ecc", category: "coding", zh: "AI 编程代理的性能优化系统，提供技能、记忆、安全与研究驱动的开发流程，适配 Claude Code、Codex、Cursor 等。", en: "Performance optimization system for coding agents with skills, memory, security and research-first workflows." },
    Curated { repo: "dietrichgebert/ponytail", category: "coding", zh: "让 AI 代理像资深工程师一样思考，强调复用现有实现、少写代码、避免过度设计。", en: "Makes your coding agent think like a lazy senior engineer: reuse first and write less code." },
    Curated { repo: "anthropics/skills", category: "productivity", zh: "Anthropic 官方 Agent Skills 仓库，提供文档、表格、演示文稿、PDF 等可复用技能与规范。", en: "Anthropic's official Agent Skills repository with reusable skills for documents, spreadsheets, slides and PDFs." },
    Curated { repo: "graphify-labs/graphify", category: "coding", zh: "把代码库、文档、SQL 模式和 PDF 变成可查询知识图谱的 Agent Skill，本地 AST 解析，无需向量库。", en: "Turns a codebase, docs, SQL schemas and PDFs into a queryable knowledge graph with local AST parsing." },
    Curated { repo: "garrytan/gstack", category: "coding", zh: "给 AI 编程代理用的工程流程技能包：代码审查、QA、危险命令防护和自带证据的 PR。", en: "Engineering skills for coding agents: code review, QA, a destructive-command guard and PRs that carry evidence." },
    Curated { repo: "leonxlnx/taste-skill", category: "design", zh: "给编程代理补上审美：艺术指导、参考图和浏览器实测，避免生成千篇一律的页面。", en: "Gives coding agents taste through art direction, reference images and browser checks instead of generic AI pages." },
    Curated { repo: "pbakaus/impeccable", category: "design", zh: "面向编程代理的设计词汇与评审技能，用 critique、audit 等指令发现并修掉 AI 味设计。", en: "A design vocabulary for coding agents with critique and audit commands that catch AI slop before it ships." },
    Curated { repo: "addyosmani/agent-skills", category: "coding", zh: "Addy Osmani 整理的生产级工程技能，覆盖规划、实现、测试与评审，适配 Claude Code、Codex、Cursor。", en: "Production-grade engineering skills for AI coding agents, covering planning, implementation, testing and review." },
    Curated { repo: "thedotmack/claude-mem", category: "productivity", zh: "为各种 AI 代理提供跨会话长期记忆：自动记录会话、压缩成上下文并在需要时注入。", en: "Persistent memory across sessions for AI agents: captures work, compresses it and injects relevant context later." },
    Curated { repo: "heygen-com/hyperframes", category: "image_video", zh: "开源 AI 视频编辑器：用 HTML 写画面并渲染成 MP4，可在 Claude Code、Codex 中使用。", en: "Open-source AI video editor: write scenes in HTML and render MP4 with Claude Code or Codex." },
    Curated { repo: "tt-a1i/archify", category: "design", zh: "把想法、计划或代码库变成交互式架构图和单页解答的 Agent Skill。", en: "Agent skill that turns an idea, plan or codebase into interactive architecture diagrams and one-page answers." },
    Curated { repo: "knowifylab/understand-anything", category: "coding", zh: "把任意代码库变成可交互知识图谱，支持探索、搜索和提问，帮助理解大型项目。", en: "Turns any codebase into an interactive knowledge graph you can explore, search and ask questions about." },
    Curated { repo: "mvanhorn/last30days-skill", category: "productivity", zh: "跨 Reddit、X、YouTube、TikTok 等来源做话题调研的 Agent Skill，汇总最近 30 天的信息。", en: "Agent skill that researches any topic across Reddit, X, YouTube, TikTok and more." },
    Curated { repo: "code-yeongyu/oh-my-openagent", category: "coding", zh: "在提示里输入关键词即可触发图工程编排的 AI 代理增强工具。", en: "Agent orchestration booster that activates graph-style multi-agent work with a keyword." },
    Curated { repo: "coreyhaines31/marketingskills", category: "writing_marketing", zh: "面向 Claude Code 等代理的营销技能：转化率优化、文案、SEO、分析和增长。", en: "Marketing skills for Claude Code and AI agents: CRO, copywriting, SEO, analytics and growth." },
    Curated { repo: "ayghri/i-have-adhd", category: "productivity", zh: "让编程代理把结论直接放到最前面、用简洁结构输出，不再把答案埋在长篇里。", en: "Stops coding agents from burying the answer and makes output short and front-loaded." },
    Curated { repo: "k-dense-ai/scientific-agent-skills", category: "science_research", zh: "科研 Agent Skills 库：177 个可验证技能与上百个科学数据库，覆盖生物、化学、医学与药物发现。", en: "Scientific Agent Skills library with validated skills and scientific databases across biology, chemistry and medicine." },
    Curated { repo: "obsidianmd/obsidian-skills", category: "productivity", zh: "教代理使用 Obsidian 以及 Markdown、Bases、JSON Canvas 等开放格式。", en: "Teaches agents to use Obsidian and open formats including Markdown, Bases and JSON Canvas." },
    Curated { repo: "yuan1z0825/nature-skills", category: "science_research", zh: "符合 Nature 论文表达与科研绘图习惯的 Skill。", en: "Skills for Nature-style academic writing and scientific figures." },
    Curated { repo: "sickn33/agentic-awesome-skills", category: "coding", zh: "包含 4000+ 可复用 AI 代理技能的大型合集，附带本地目录检索、CLI、MCP 与插件。", en: "A large library of reusable AI agent skills with local catalog discovery, CLI, MCP and plugins." },
    Curated { repo: "wshobson/agents", category: "coding", zh: "跨 Claude Code、Codex、Cursor 等工具的插件、代理、技能与命令市场。", en: "A marketplace of plugins, agents, skills and commands for Claude Code, Codex, Cursor and other tools." },
    Curated { repo: "voltagent/claude-code-skills", category: "coding", zh: "整理自官方团队与社区的 1000+ Claude Code 技能合集。", en: "A curated collection of 1000+ Claude Code skills from official teams and the community." },
    Curated { repo: "alirezarezvani/claude-skills", category: "coding", zh: "410 个 Claude Code 技能与代理：工程、营销、产品、合规、研究、财务与日常效率。", en: "410 Claude Code skills and agents for engineering, marketing, product, compliance, research, finance and productivity." },
    Curated { repo: "yikart/aitoearn", category: "writing_marketing", zh: "用 AI 自动创作并发布内容到抖音、快手、视频号、小红书等平台的技能与工具。", en: "AI skills and tools for creating and auto-publishing content to Douyin, Kuaishou, Xiaohongshu and more." },
    Curated { repo: "phuryn/pm-skills", category: "data_business", zh: "产品经理技能市场：100+ 技能、命令与插件，覆盖发现、策略、执行、发布和增长。", en: "Product management skill marketplace: 100+ skills, commands and plugins from discovery to launch and growth." },
    Curated { repo: "jimliu/baoyu-skills", category: "other", zh: "宝玉整理的 Agent Skills 合集，面向 Claude Code、Codex 等工具。", en: "Baoyu's collection of Agent Skills for Claude Code, Codex and other agents." },
    Curated { repo: "titanwings/distilly", category: "productivity", zh: "把某个人或同事的思维方式蒸馏成任意 Agent 可复用的 Skill。", en: "Distills how someone thinks into reusable skills for any agent or bot." },
    Curated { repo: "jnmetacode/agency-agents-zh", category: "other", zh: "277 个即插即用的中文 AI 专家角色，覆盖 20 个部门，支持 Claude Code、Cursor 等 20 种工具。", en: "277 plug-and-play Chinese AI expert roles across 20 departments for Claude Code, Cursor and other tools." },
    Curated { repo: "composio-community/awesome-codex-skills", category: "coding", zh: "面向 Codex CLI 与 API 的实用技能清单，用来自动化开发工作流。", en: "A curated list of practical Codex skills for automating workflows across the Codex CLI and API." },
    Curated { repo: "davepoon/buildwithclaude", category: "coding", zh: "查找 Claude Skills、Agents、Commands、Hooks、Plugins 与市场合集的统一入口。", en: "A single hub to find Claude Skills, Agents, Commands, Hooks, Plugins and marketplace collections." },
    Curated { repo: "ciembor/agent-rules-books", category: "coding", zh: "把 Clean Code、重构、DDD、DDIA 等经典书的原则变成 AGENTS.md 规则与技能。", en: "Turns classic books such as Clean Code, Refactoring, DDD and DDIA into AGENTS.md rules and skills." },
    Curated { repo: "sanjeed5/awesome-cursor-rules-mdc", category: "coding", zh: "精选的 Cursor Rules .mdc 文件清单。", en: "A curated list of awesome Cursor Rules .mdc files." },
    Curated { repo: "flyeric0212/cursor-rules", category: "coding", zh: "收集多种编程语言和框架的 Cursor 规则文件。", en: "A collection of Cursor rule files for many programming languages and frameworks." },
    Curated { repo: "microsoft/power-platform-skills", category: "coding", zh: "微软官方 Power Platform 技能与插件市场，面向 GitHub Copilot 等代理，提供构建与部署解决方案的技能。", en: "Microsoft's Power Platform plugin marketplace with reusable skills for building and deploying solutions with AI agents." },
    Curated { repo: "binance/binance-skills-hub", category: "data_business", zh: "币安开放技能中心，让 AI 代理原生访问加密货币能力。", en: "Binance's open skills hub that gives AI agents native access to crypto capabilities." },
    Curated { repo: "data-goblin/power-bi-agentic-development", category: "data_business", zh: "Power BI 与 Microsoft Fabric 的 AI 技能、子代理与钩子市场，覆盖语义模型、DAX、TMDL 与报表。", en: "Power BI and Microsoft Fabric skills, subagents and hooks for semantic models, DAX, TMDL and reports." },
    Curated { repo: "numman-ali/n-skills", category: "coding", zh: "面向 AI 代理的精选插件市场，可用于 Claude Code、Codex 与 openskills。", en: "A curated plugin marketplace for AI agents that works with Claude Code, Codex and openskills." },
    Curated { repo: "mocasus/unprompted", category: "design", zh: "面向编程代理的艺术指导网页设计引擎与反 AI 味过滤器，输出通过 WCAG 检查的设计方案。", en: "An art-directed web design engine and anti-slop filter for coding agents with WCAG-checked archetypes." },
    Curated { repo: "hoangnguyen0403/agent-skills-standard", category: "coding", zh: "按编程语言与框架整理的最佳实践技能标准，帮助代理遵循项目规范。", en: "Agent skill standards and best practices for programming languages and frameworks." },
    Curated { repo: "mhfed/vn-law-check", category: "security_legal", zh: "按越南法规审查网站合规性的代理技能，适配 Claude Code、Cursor 等。", en: "An agent skill that audits website legal compliance against Vietnamese regulations for Claude Code and Cursor." },
    Curated { repo: "jeremylongshore/tons-of-skills-marketplace", category: "coding", zh: "模型无关的 Agent 技能平台，提供统一技能层、适配器与 ccpi 包管理器。", en: "A model-agnostic agent skills platform with a canonical layer, adapters and the ccpi package manager." },
    Curated { repo: "francyjglisboa/agent-skills-platform", category: "coding", zh: "用于构建、测试与治理 Agent 技能生命周期的市场平台，支持发现、更新、回滚与隔离。", en: "A platform to build, test and govern agent skill lifecycles through discovery, updates, rollback and quarantine." },
    Curated { repo: "nanmicoder/cc-haha", category: "productivity", zh: "本地优先的 Claude Code / AI Agent 桌面工作台，集成多代理协作、Diff、技能市场与多模型。", en: "A local-first Claude Code and AI agent desktop workspace with multi-agent teams, diffs, a skills marketplace and multiple models." },
    Curated { repo: "paperclipai/paperclip", category: "productivity", zh: "开源 AI 代理管理应用，用于管理团队中的代理与工作流。", en: "An open-source app for managing agents at work." },
    Curated { repo: "librechat-ai/librechat", category: "other", zh: "开源自托管 AI 平台，统一接入多种模型，支持 Agents、MCP、Skills、代码解释器与多模态。", en: "An open-source self-hosted AI platform with unified access to models, agents, MCP, skills, code interpreter and multimodal chat." },
    Curated { repo: "conardli/garden-skills", category: "design", zh: "ConardLi 的开源 Skills 合集，覆盖网页设计、知识检索与图像生成。", en: "ConardLi's open-source skills collection covering web design, knowledge retrieval and image generation." },
    Curated { repo: "wuyoscar/gpt-image2-skill", category: "image_video", zh: "GPT Image 2 系列提示词库与 Agent Skill/CLI，用于图像生成与编辑。", en: "A GPT Image prompt gallery with an agent skill and CLI for image generation and editing." },
    Curated { repo: "dacnay816y62-hub/cinema-dna-21x9x3", category: "image_video", zh: "电影感图像生成、分镜与视频前期技能：AI 导演、摄影、胶片质感与色彩设计。", en: "A cinematic image generation, storyboard and pre-production skill for AI direction, film look and color design." },
    Curated { repo: "agricidaniel/banana-claude", category: "image_video", zh: "Claude Code 的 AI 图像生成技能，由 Gemini 驱动的创意总监。", en: "An AI image generation skill for Claude Code, a creative director powered by Gemini." },
    Curated { repo: "tait-tt/tait-crt-interface-skill", category: "image_video", zh: "Codex 图像生成技能，把照片或文字描述转成复古 CRT 界面插画。", en: "A Codex image generation skill that turns photos or prompts into retro CRT-interface illustrations." },
    Curated { repo: "sunchaokun/ppt-design-skill", category: "design", zh: "专业 PPT 设计技能：从需求分析、风格选择到可编辑 PPTX 交付。", en: "A precision presentation design skill from requirement analysis and style choice to editable PPTX output." },
    Curated { repo: "rimagination/h3lite", category: "image_video", zh: "用 MiniMax H3 与 ComfyUI 在本机生成带同步声音的视频的 Codex 技能。", en: "A Codex skill for local text-to-video and image-to-video generation with synchronized audio using MiniMax and ComfyUI." },
    Curated { repo: "akcodez/higgsfield-claude-skills", category: "image_video", zh: "19 个 Claude Code 技能，基于 Higgsfield AI 自动完成图像生成、视频创作与 UGC 广告流程。", en: "19 Claude Code skills for Higgsfield AI image generation, video creation and UGC ad pipelines." },
    Curated { repo: "bergside/design-md-chrome", category: "design", zh: "Chrome 扩展：从任意网站提取样式并生成 DESIGN.md 与设计技能。", en: "A Chrome extension that extracts styles from any website and generates DESIGN.md files and design skills." },
    Curated { repo: "ethanplusai/designtaste", category: "design", zh: "代理设计技能、网站设计灵感库与零鉴权 MCP 服务。", en: "An agent design skill, website design inspiration gallery and zero-auth MCP server." },
    Curated { repo: "komako-workshop/awesome-tested-design-skills", category: "design", zh: "经过并排测试的 807+ 开源 UI、前端、动效、3D 与视频设计技能合集。", en: "807+ tested open-source UI, frontend, motion, 3D and video design skills compared side by side." },
    Curated { repo: "alexiseverage/aesthetic-frontend-skills", category: "design", zh: "用于打造精美网页前端的实验性代理设计技能。", en: "Experimental agent skills for building aesthetically strong web frontends." },
    Curated { repo: "uxcel-lab/product-skills", category: "design", zh: "来自 Uxcel 学习库的 UX 设计与产品管理技能。", en: "Expert UX design and product management skills built from the Uxcel learning library." },
    Curated { repo: "tammo1007/alyn", category: "other", zh: "每周排名的 AI 技能目录，提供 CLI 与 MCP，面向 Claude Code、Cursor、Codex。", en: "Weekly ranked AI skills directory with a CLI and MCP for Claude Code, Cursor and Codex." },
];

fn curated_for(full_name: &str) -> Option<&'static Curated> {
    let lower = full_name.to_ascii_lowercase();
    CURATED.iter().find(|item| item.repo == lower)
}

fn category_labels(key: &str) -> (&'static str, &'static str) {
    CATEGORIES
        .iter()
        .find(|(id, _, _)| *id == key)
        .map(|(_, zh, en)| (*zh, *en))
        .unwrap_or(("其他", "Other"))
}

fn classify(full_name: &str, description: &str, topics: &[String]) -> &'static str {
    let mut haystack = format!("{full_name} {description}").to_ascii_lowercase();
    for topic in topics {
        haystack.push(' ');
        haystack.push_str(&topic.to_ascii_lowercase());
    }
    let tokens: HashSet<&str> = haystack
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();

    fn score(tokens: &HashSet<&str>, haystack: &str, keywords: &[&str]) -> i32 {
        let mut total = 0;
        for keyword in keywords {
            if keyword.contains('-') || keyword.contains(' ') {
                if haystack.contains(keyword) {
                    total += 2;
                }
            } else if tokens.contains(keyword) {
                total += 1;
            }
        }
        total
    }

    const CODING: &[&str] = &[
        "code", "coding", "developer", "programming", "code-review", "codebase", "debug",
        "debugging", "refactor", "refactoring", "testing", "tdd", "devops", "git",
        "pull-request", "engineering", "software", "architecture", "compiler",
        "reverse-engineering", "binary", "android", "sdk", "api",
    ];
    const DESIGN: &[&str] = &[
        "design", "designer", "ui", "ux", "figma", "css", "tailwind", "shadcn", "web-design",
        "ui-design", "design-system", "mockup", "wireframe", "webdesign", "aesthetic", "taste",
        "frontend",
    ];
    const IMAGE_VIDEO: &[&str] = &[
        "image", "images", "image-generation", "ai-image-prompts", "photo", "photography",
        "video", "videos", "ai-video", "video-generation", "animation", "motion", "cinematic",
        "storyboard", "film", "comfyui", "illustration", "3d", "thumbnail",
    ];
    const WRITING_MARKETING: &[&str] = &[
        "writing", "copywriting", "seo", "marketing", "content", "blog", "newsletter",
        "social-media", "xiaohongshu", "douyin", "auto-publish", "translation",
        "email-marketing", "growth", "copy",
    ];
    const SCIENCE: &[&str] = &[
        "science", "scientific", "research", "bioinformatics", "chemistry", "medicine",
        "medical", "genomics", "drug-discovery", "academic", "paper", "papers", "nature",
        "physics", "math", "mathematics",
    ];
    const PRODUCTIVITY: &[&str] = &[
        "productivity", "memory", "note", "notes", "obsidian", "automation", "workflow",
        "workflows", "task", "tasks", "calendar", "email", "meeting", "office", "document",
        "documents", "pdf", "docx", "xlsx", "pptx", "knowledge-management",
        "project-management",
    ];
    const DATA_BUSINESS: &[&str] = &[
        "data", "sql", "database", "analytics", "spreadsheet", "power-bi", "dax", "tmdl",
        "tableau", "fabric", "finance", "financial", "sales", "product-management",
        "business", "crypto", "trading",
    ];
    const SECURITY_LEGAL: &[&str] = &[
        "security", "pentest", "vulnerability", "audit", "compliance", "legal", "law",
        "privacy", "gdpr", "osint", "malware", "forensics",
    ];

    let scored: [(&'static str, i32); 8] = [
        ("coding", score(&tokens, &haystack, CODING)),
        ("design", score(&tokens, &haystack, DESIGN)),
        ("image_video", score(&tokens, &haystack, IMAGE_VIDEO)),
        ("writing_marketing", score(&tokens, &haystack, WRITING_MARKETING)),
        ("science_research", score(&tokens, &haystack, SCIENCE)),
        ("productivity", score(&tokens, &haystack, PRODUCTIVITY)),
        ("data_business", score(&tokens, &haystack, DATA_BUSINESS)),
        ("security_legal", score(&tokens, &haystack, SECURITY_LEGAL)),
    ];
    let mut best = ("other", 0);
    for (key, value) in scored {
        if value > best.1 {
            best = (key, value);
        }
    }
    best.0
}

fn topic_label_zh(topic: &str) -> Option<&'static str> {
    Some(match topic.to_ascii_lowercase().as_str() {
        "claude-code" | "claude" => "Claude Code",
        "codex" | "codex-skills" => "Codex",
        "cursor" => "Cursor",
        "code-review" => "代码审查",
        "code-analysis" => "代码分析",
        "design" | "design-system" => "设计",
        "ui-design" | "web-design" => "界面与网页设计",
        "frontend" => "前端",
        "marketing" => "营销",
        "seo" => "SEO",
        "memory" => "长期记忆",
        "automation" => "自动化",
        "workflow" => "工作流",
        "video" | "ai-video" => "视频",
        "image-generation" => "图像生成",
        "ai-image-prompts" => "图像提示词",
        "productivity" => "效率",
        "science" | "scientific-computing" => "科研",
        "data-analysis" | "data" => "数据分析",
        "security" => "安全",
        "testing" => "测试",
        "devops" => "DevOps",
        "mcp" => "MCP",
        "knowledge-graph" => "知识图谱",
        "diagrams" => "图表",
        "storyboards" => "分镜",
        "presentation" => "演示文稿",
        _ => return None,
    })
}

fn fallback_zh(category: &str, topics: &[String], description: &str) -> String {
    let (label, _) = category_labels(category);
    let lower = description.to_lowercase();
    let mut unique: Vec<String> = Vec::new();
    const CAPABILITIES: &[(&[&str], &str)] = &[
        (&["code review", "review code"], "代码审查"),
        (&["security", "vulnerability", "audit"], "安全审计"),
        (&["video", "motion graphic", "remotion"], "视频制作"),
        (&["image generation", "image editing", "poster"], "图像生成"),
        (&["ui/ux", "ui design", "interface design", "frontend"], "界面设计"),
        (&["presentation", "slides", "powerpoint"], "演示文稿"),
        (&["spreadsheet", "excel", "worksheet"], "电子表格"),
        (&["pdf"], "PDF 处理"),
        (&["browser", "playwright", "computer use"], "浏览器自动化"),
        (&["documentation", "docs", "readme"], "文档编写"),
        (&["research", "academic", "paper"], "学术研究"),
        (&["marketing", "copywriting", "seo"], "营销增长"),
        (&["database", "sql", "postgres"], "数据库"),
        (&["api", "endpoint", "rest", "graphql"], "API 接口"),
        (&["deploy", "docker", "devops", "kubernetes"], "部署运维"),
        (&["testing", "tests", "qa"], "测试"),
        (&["debug", "debugging", "troubleshoot"], "调试排错"),
        (&["android", "apk"], "安卓开发"),
        (&["ios", "swift", "xcode"], "iOS 开发"),
        (&["memory", "knowledge graph"], "记忆与知识管理"),
        (&["obsidian", "notes", "markdown"], "笔记与 Markdown"),
        (&["mcp", "model context protocol"], "MCP 集成"),
    ];
    for (keywords, label) in CAPABILITIES {
        if keywords.iter().any(|keyword| lower.contains(keyword)) && !unique.iter().any(|item| item == label) {
            unique.push((*label).to_string());
        }
    }
    for topic in topics {
        if let Some(label) = topic_label_zh(topic)
            && !unique.iter().any(|item| item == label)
        {
            unique.push(label.to_string());
        }
    }
    if unique.is_empty() {
        format!("{label}方向的 Agent 技能仓库。")
    } else {
        unique.truncate(5);
        format!("{label}方向的 Agent 技能，覆盖{}。", unique.join("、"))
    }
}

fn detect_access(description: &str, topics: &[String]) -> &'static str {
    let mut haystack = description.to_ascii_lowercase();
    for topic in topics {
        haystack.push(' ');
        haystack.push_str(&topic.to_ascii_lowercase());
    }
    const COMMERCIAL: &[&str] = &[
        "paid", "pricing", "subscription", "commercial", "enterprise", "saas", "premium",
        "freemium", "purchase",
    ];
    if COMMERCIAL.iter().any(|keyword| haystack.contains(keyword)) {
        "mixed"
    } else {
        "free"
    }
}

fn is_skill_repo(repo: &GithubRepo, curated: bool) -> bool {
    if curated {
        return true;
    }
    let text = format!("{} {}", repo.name, repo.description.clone().unwrap_or_default())
        .to_ascii_lowercase();
    text.contains("skill")
        || repo.topics.iter().any(|topic| {
            let topic = topic.to_ascii_lowercase();
            topic.contains("skill") || topic == "cursor-rules" || topic == "agents-md"
        })
}

fn map_repo(repo: &GithubRepo) -> Option<MarketSkill> {
    let curated = curated_for(&repo.full_name);
    if repo.archived || !is_skill_repo(repo, curated.is_some()) {
        return None;
    }
    let raw_description = repo
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let topics: Vec<String> = repo.topics.iter().take(10).cloned().collect();
    let category = curated
        .map(|item| item.category)
        .unwrap_or_else(|| classify(&repo.full_name, raw_description.unwrap_or_default(), &topics));
    let (category_zh, category_en) = category_labels(category);
    let description_en = curated
        .map(|item| item.en.to_string())
        .or_else(|| raw_description.map(str::to_string))
        .unwrap_or_else(|| format!("Agent skill repository on GitHub ({category_en})."));
    let description_zh = curated
        .map(|item| item.zh.to_string())
        .unwrap_or_else(|| fallback_zh(category, &topics, raw_description.unwrap_or_default()));
    let license = repo
        .license
        .as_ref()
        .and_then(|license| license.spdx_id.as_deref())
        .filter(|value| !value.is_empty() && *value != "NOASSERTION")
        .map(str::to_string);
    Some(MarketSkill {
        id: format!("github:{}", repo.full_name.to_ascii_lowercase()),
        repo: repo.full_name.clone(),
        name: repo.name.clone(),
        url: repo.html_url.clone(),
        description_en,
        description_zh,
        stars: repo.stargazers_count,
        forks: repo.forks_count,
        language: repo.language.clone(),
        topics,
        category: category.to_string(),
        category_zh: category_zh.to_string(),
        category_en: category_en.to_string(),
        access: detect_access(raw_description.unwrap_or_default(), &repo.topics).to_string(),
        license,
        updated_at: repo.pushed_at.clone(),
        curated: curated.is_some(),
    })
}

fn build_categories(items: &[MarketSkill]) -> Vec<MarketCategory> {
    CATEGORIES
        .iter()
        .map(|(key, zh, en)| MarketCategory {
            key: (*key).to_string(),
            label_zh: (*zh).to_string(),
            label_en: (*en).to_string(),
            count: items.iter().filter(|item| item.category == *key).count(),
        })
        .collect()
}

fn build_payload(
    repos: Vec<GithubRepo>,
    scanned: usize,
    queries: Vec<String>,
    warnings: Vec<String>,
) -> MarketPayload {
    let mut seen = HashSet::new();
    let mut items: Vec<MarketSkill> = Vec::new();
    for repo in &repos {
        let key = repo.full_name.to_ascii_lowercase();
        if !seen.insert(key) {
            continue;
        }
        if let Some(item) = map_repo(repo) {
            items.push(item);
        }
    }
    items.sort_by(|left, right| {
        right
            .stars
            .cmp(&left.stars)
            .then_with(|| left.repo.to_ascii_lowercase().cmp(&right.repo.to_ascii_lowercase()))
    });
    items.truncate(MAX_MARKET_ITEMS);
    let categories = build_categories(&items);
    MarketPayload {
        items,
        fetched_at: chrono::Utc::now().to_rfc3339(),
        scanned,
        categories,
        queries,
        warnings,
        stale: false,
        origin: "live".into(),
    }
}

fn github_token() -> Option<String> {
    ["GITHUB_TOKEN", "CODECAULDRON_GITHUB_TOKEN"]
        .iter()
        .find_map(|key| std::env::var(key).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn github_search(query: &str) -> CcResult<Vec<GithubRepo>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| CcError::new("GITHUB_CLIENT_ERROR", format!("无法创建 GitHub 客户端: {error}")))?;
    let mut url = url::Url::parse(GITHUB_SEARCH_URL)
        .map_err(|error| CcError::new("GITHUB_CLIENT_ERROR", format!("GitHub 地址无效: {error}")))?;
    url.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("sort", "stars")
        .append_pair("order", "desc")
        .append_pair("per_page", &PER_PAGE.to_string());
    let mut request = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", USER_AGENT);
    if let Some(token) = github_token() {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let response = request.send().map_err(|error| {
        CcError::new("GITHUB_UNREACHABLE", format!("GitHub 搜索请求失败: {error}")).retryable()
    })?;
    let status = response.status();
    let body = response.text().unwrap_or_default();
    if !status.is_success() {
        let message = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .get("message")
                    .and_then(|item| item.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
        let code = if status.as_u16() == 403 || status.as_u16() == 429 {
            "GITHUB_RATE_LIMITED"
        } else {
            "GITHUB_ERROR"
        };
        return Err(CcError::new(code, format!("GitHub 搜索失败: {message}")));
    }
    let parsed: GithubSearchResponse = serde_json::from_str(&body)
        .map_err(|error| CcError::new("GITHUB_BAD_RESPONSE", format!("GitHub 返回无法解析: {error}")))?;
    Ok(parsed.items)
}

struct MarketFetch {
    repos: Vec<GithubRepo>,
    scanned: usize,
    queries: Vec<String>,
    warnings: Vec<String>,
    succeeded: usize,
}

fn fetch_market_network() -> MarketFetch {
    let mut fetch = MarketFetch {
        repos: Vec::new(),
        scanned: 0,
        queries: Vec::new(),
        warnings: Vec::new(),
        succeeded: 0,
    };
    for chunk in MARKET_QUERIES.chunks(FETCH_CONCURRENCY) {
        let results: Vec<(&str, CcResult<Vec<GithubRepo>>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|query| {
                    let query = *query;
                    scope.spawn(move || (query, github_search(query)))
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| match handle.join() {
                    Ok(result) => result,
                    Err(_) => (
                        "unknown",
                        Err(CcError::new("GITHUB_TASK_FAILED", "GitHub 搜索线程异常")),
                    ),
                })
                .collect()
        });
        for (query, result) in results {
            fetch.queries.push(query.to_string());
            match result {
                Ok(items) => {
                    fetch.succeeded += 1;
                    fetch.scanned += items.len();
                    fetch.repos.extend(items);
                }
                Err(error) => fetch.warnings.push(format!("{query}: {}", error.message)),
            }
        }
    }
    fetch
}

fn read_cached(path: &Path) -> Option<MarketPayload> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<MarketPayload>(&text).ok()
}

fn cache_age_seconds(fetched_at: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(fetched_at)
        .map(|time| (chrono::Utc::now() - time.with_timezone(&chrono::Utc)).num_seconds())
        .unwrap_or(0)
}

fn save_cached(path: &Path, payload: &MarketPayload) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(payload) {
        let temp = path.with_extension("json.tmp");
        if fs::write(&temp, text).is_ok() {
            let _ = fs::rename(&temp, path);
        }
    }
}

fn sort_and_truncate(items: &mut Vec<MarketSkill>) {
    items.sort_by(|left, right| {
        right
            .stars
            .cmp(&left.stars)
            .then_with(|| left.repo.to_ascii_lowercase().cmp(&right.repo.to_ascii_lowercase()))
    });
    items.truncate(MAX_MARKET_ITEMS);
}

fn payload_with_items(
    items: Vec<MarketSkill>,
    fetched_at: String,
    scanned: usize,
    queries: Vec<String>,
    warnings: Vec<String>,
    stale: bool,
    origin: &str,
) -> MarketPayload {
    let categories = build_categories(&items);
    MarketPayload {
        items,
        fetched_at,
        scanned,
        categories,
        queries,
        warnings,
        stale,
        origin: origin.to_string(),
    }
}

pub fn read_bundled_market(path: &Path) -> Option<MarketPayload> {
    let text = fs::read_to_string(path).ok()?;
    let mut payload: MarketPayload = serde_json::from_str(&text).ok()?;
    if payload.items.is_empty() {
        return None;
    }
    payload.origin = "bundled".into();
    payload.stale = false;
    Some(payload)
}

fn merge_items(primary: &MarketPayload, fallback: &MarketPayload) -> Vec<MarketSkill> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for item in primary.items.iter().chain(fallback.items.iter()) {
        if seen.insert(item.id.clone()) {
            items.push(item.clone());
        }
    }
    sort_and_truncate(&mut items);
    items
}

fn empty_payload() -> MarketPayload {
    payload_with_items(Vec::new(), String::new(), 0, Vec::new(), Vec::new(), true, "empty")
}

pub fn load_market(bundled_path: Option<&Path>, cache_path: &Path) -> MarketPayload {
    let bundled = bundled_path.and_then(read_bundled_market);
    let cached = read_cached(cache_path);
    match (cached, bundled) {
        (Some(cache), Some(bundle)) => {
            let age = cache_age_seconds(&cache.fetched_at);
            let fresh = age >= 0 && age < CACHE_TTL_SECONDS;
            let items = merge_items(&cache, &bundle);
            payload_with_items(
                items,
                cache.fetched_at.clone(),
                cache.scanned + bundle.scanned,
                cache.queries.clone(),
                cache.warnings.clone(),
                !fresh,
                "cache",
            )
        }
        (Some(mut cache), None) => {
            let age = cache_age_seconds(&cache.fetched_at);
            cache.stale = !(age >= 0 && age < CACHE_TTL_SECONDS);
            cache.origin = "cache".into();
            cache
        }
        (None, Some(mut bundle)) => {
            bundle.stale = true;
            bundle.origin = "bundled".into();
            bundle
        }
        (None, None) => empty_payload(),
    }
}

pub fn refresh_market(cache_path: &Path) -> CcResult<MarketPayload> {
    if let Some(cached) = read_cached(cache_path) {
        let age = cache_age_seconds(&cached.fetched_at);
        if age >= 0 && age < REFRESH_THROTTLE_SECONDS {
            let mut payload = cached;
            payload.stale = false;
            payload.origin = "cache".into();
            return Ok(payload);
        }
    }
    let fetch = fetch_market_network();
    if fetch.succeeded == 0 {
        return Err(CcError::new(
            "GITHUB_UNAVAILABLE",
            format!("无法连接 GitHub 技能索引: {}", fetch.warnings.join("；")),
        ));
    }
    let payload = build_payload(fetch.repos, fetch.scanned, fetch.queries, fetch.warnings);
    save_cached(cache_path, &payload);
    Ok(payload)
}

pub fn load_or_fetch_market(cache_path: &Path, refresh: bool) -> CcResult<MarketPayload> {
    if !refresh && let Some(cached) = read_cached(cache_path) {
        let age = cache_age_seconds(&cached.fetched_at);
        if age >= 0 && age < CACHE_TTL_SECONDS {
            return Ok(cached);
        }
    }
    match refresh_market(cache_path) {
        Ok(payload) => Ok(payload),
        Err(error) => {
            if let Some(mut cached) = read_cached(cache_path) {
                cached.warnings.push(error.message);
                cached.stale = true;
                Ok(cached)
            } else {
                Err(error)
            }
        }
    }
}

pub fn filter_market(payload: &MarketPayload, query: &str) -> MarketPayload {
    let lowered_query = query.to_lowercase();
    let mut terms: Vec<(String, usize)> = query
        .split_whitespace()
        .map(|term| (term.to_lowercase(), 4usize))
        .filter(|(term, _)| !term.is_empty())
        .collect();
    for (source, expansions) in QUERY_EXPANSIONS {
        if !lowered_query.contains(source) {
            continue;
        }
        for expansion in *expansions {
            if let Some(existing) = terms.iter_mut().find(|(term, _)| term == expansion) {
                existing.1 = existing.1.max(2);
            } else {
                terms.push(((*expansion).to_string(), 2));
            }
        }
    }
    let mut scored: Vec<(usize, &MarketSkill)> = payload
        .items
        .iter()
        .filter_map(|item| {
            let haystack = format!(
                "{} {} {} {} {}",
                item.repo,
                item.description_en,
                item.description_zh,
                item.category_en,
                item.topics.join(" ")
            )
            .to_ascii_lowercase();
            if terms.is_empty() {
                return Some((0, item));
            }
            let score = terms
                .iter()
                .filter(|(term, _)| haystack.contains(term.as_str()))
                .map(|(_, weight)| *weight)
                .sum::<usize>();
            (score > 0).then_some((score, item))
        })
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.1.stars.cmp(&left.1.stars))
            .then_with(|| left.1.repo.cmp(&right.1.repo))
    });
    let items: Vec<MarketSkill> = scored.into_iter().map(|(_, item)| item.clone()).collect();
    payload_with_items(
        items,
        payload.fetched_at.clone(),
        payload.scanned,
        vec![query.to_string()],
        payload.warnings.clone(),
        payload.stale,
        &payload.origin,
    )
}

pub fn build_market_from_search_bodies(
    bodies: &[(String, String)],
    queries: Vec<String>,
) -> CcResult<MarketPayload> {
    let mut repos = Vec::new();
    let mut scanned = 0usize;
    for (name, body) in bodies {
        let parsed: GithubSearchResponse = serde_json::from_str(body).map_err(|error| {
            CcError::new(
                "GITHUB_BAD_RESPONSE",
                format!("快照响应 {name} 无法解析: {error}"),
            )
        })?;
        scanned += parsed.items.len();
        repos.extend(parsed.items);
    }
    Ok(build_payload(repos, scanned, queries, Vec::new()))
}

fn search_cache_path(cache_dir: &Path) -> std::path::PathBuf {
    cache_dir.join("skill-market-search.json")
}

fn read_search_cache(cache_dir: &Path) -> SearchCache {
    fs::read_to_string(search_cache_path(cache_dir))
        .ok()
        .and_then(|text| serde_json::from_str::<SearchCache>(&text).ok())
        .unwrap_or(SearchCache {
            entries: Vec::new(),
        })
}

pub fn search_market(query: &str, cache_dir: &Path, refresh: bool) -> CcResult<MarketPayload> {
    let query = query.trim();
    if query.is_empty() {
        return Err(CcError::validation("请输入要搜索的技能关键词"));
    }
    if query.chars().count() > 96 {
        return Err(CcError::validation("搜索关键词不能超过 96 个字符"));
    }
    let key = query.to_ascii_lowercase();
    let mut cache = read_search_cache(cache_dir);
    if let Some(entry) = cache.entries.iter().find(|entry| entry.query == key) {
        let age = cache_age_seconds(&entry.fetched_at);
        if age >= 0 && age < SEARCH_CACHE_TTL_SECONDS && (!refresh || age < 20) {
            return Ok(entry.payload.clone());
        }
    }

    let github_query = if query.contains(':') || query.contains('"') {
        query.to_string()
    } else {
        format!("{query} skill in:name,description,topics")
    };
    let repos = github_search(&github_query)?;
    let payload = build_payload(repos, 0, vec![github_query], Vec::new());
    if let Some(existing) = cache.entries.iter_mut().find(|entry| entry.query == key) {
        existing.fetched_at = payload.fetched_at.clone();
        existing.payload = payload.clone();
    } else {
        cache.entries.push(SearchCacheEntry {
            query: key,
            fetched_at: payload.fetched_at.clone(),
            payload: payload.clone(),
        });
    }
    if cache.entries.len() > 24 {
        cache.entries.remove(0);
    }
    if fs::create_dir_all(cache_dir).is_ok()
        && let Ok(text) = serde_json::to_string(&cache)
    {
        let _ = fs::write(search_cache_path(cache_dir), text);
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(full_name: &str, stars: u64, description: &str, topics: &[&str]) -> GithubRepo {
        GithubRepo {
            full_name: full_name.to_string(),
            name: full_name.rsplit('/').next().unwrap_or(full_name).to_string(),
            html_url: format!("https://github.com/{full_name}"),
            description: Some(description.to_string()),
            stargazers_count: stars,
            forks_count: stars / 10,
            language: Some("Markdown".to_string()),
            topics: topics.iter().map(|topic| (*topic).to_string()).collect(),
            license: None,
            pushed_at: Some("2026-12-01T00:00:00Z".to_string()),
            archived: false,
        }
    }

    #[test]
    fn maps_curated_repositories_with_bilingual_explanations() {
        let item = map_repo(&repo(
            "anthropics/skills",
            213_000,
            "Public repository for Agent Skills",
            &["agent-skills"],
        ))
        .expect("curated repo is kept");
        assert!(item.curated);
        assert_eq!(item.category, "productivity");
        assert!(item.description_zh.contains("Anthropic"));
        assert!(item.description_en.contains("Agent Skills"));
        assert_eq!(item.id, "github:anthropics/skills");
        assert_eq!(item.access, "free");
    }

    #[test]
    fn classifies_image_video_design_and_coding_skills() {
        let image = map_repo(&repo(
            "someone/gpt-image-skill",
            900,
            "Agent skill for AI image generation and editing",
            &["image-generation", "agent-skills"],
        ))
        .expect("image skill");
        assert_eq!(image.category, "image_video");
        assert!(image.description_zh.contains("生图与影音"));

        let design = map_repo(&repo(
            "someone/taste-skill",
            800,
            "Agent skills that give coding agents taste for UI design",
            &["agent-skills", "ui-design"],
        ))
        .expect("design skill");
        assert_eq!(design.category, "design");

        let coding = map_repo(&repo(
            "someone/review-skill",
            700,
            "Production code review skill for developer agents",
            &["agent-skills", "code-review"],
        ))
        .expect("coding skill");
        assert_eq!(coding.category, "coding");
    }

    #[test]
    fn sorts_by_stars_deduplicates_and_filters_non_skills() {
        let repos = vec![
            repo("b/low", 10, "A small agent skill for git workflows", &["agent-skills"]),
            repo("a/top", 900, "A popular code review skill for developer agents", &["claude-skills"]),
            repo("a/top", 900, "A popular code review skill for developer agents", &["claude-skills"]),
            repo("x/website", 5_000, "A personal website and blog", &["blog"]),
        ];
        let payload = build_payload(repos, 4, vec!["q".into()], vec![]);
        let names: Vec<&str> = payload.items.iter().map(|item| item.repo.as_str()).collect();
        assert_eq!(names, vec!["a/top", "b/low"]);
        assert!(payload
            .categories
            .iter()
            .any(|category| category.key == "coding" && category.count == 2));
    }

    #[test]
    fn detects_commercial_and_free_access() {
        assert_eq!(detect_access("Freemium skill marketplace with pricing", &[]), "mixed");
        assert_eq!(detect_access("Open-source agent skills", &["skills".into()]), "free");
    }

    #[test]
    fn falls_back_to_topic_based_chinese_explanation() {
        let item = map_repo(&repo(
            "someone/unknown-skill",
            120,
            "Utilities for marketing and seo",
            &["marketing", "seo", "agent-skills"],
        ))
        .expect("skill");
        assert!(!item.curated);
        assert!(item.description_zh.contains("营销"));
        assert!(item.description_zh.contains("SEO"));
        assert_eq!(item.description_en, "Utilities for marketing and seo");
    }

    #[test]
    fn caches_and_rejects_empty_search_queries() {
        let temp = tempfile::TempDir::new().expect("temp dir");
        let error = search_market("  ", temp.path(), false).expect_err("empty query");
        assert_eq!(error.code, "VALIDATION_ERROR");
        let long = "x".repeat(97);
        assert!(search_market(&long, temp.path(), false).is_err());
    }

    #[test]
    #[ignore = "hits the live GitHub search API"]
    fn fetches_live_market_and_free_form_search() {
        let temp = tempfile::TempDir::new().expect("temp dir");
        let cache_path = temp.path().join("skill-market.json");
        let payload = load_or_fetch_market(&cache_path, true).expect("live market");
        assert!(!payload.items.is_empty());
        assert!(payload
            .items
            .windows(2)
            .all(|pair| pair[0].stars >= pair[1].stars));
        let non_empty_categories = payload
            .categories
            .iter()
            .filter(|category| category.count > 0)
            .count();
        assert!(non_empty_categories >= 3, "categories: {non_empty_categories}");
        eprintln!(
            "market items={} scanned={} categories={} warnings={}",
            payload.items.len(),
            payload.scanned,
            non_empty_categories,
            payload.warnings.len()
        );
        for item in payload.items.iter().take(12) {
            eprintln!(
                "  {} stars={} category={} zh={}",
                item.repo, item.stars, item.category, item.description_zh
            );
        }
        assert!(cache_path.is_file());
        let cached = load_or_fetch_market(&cache_path, false).expect("cached market");
        assert_eq!(cached.items.len(), payload.items.len());

        let searched = search_market("image generation", temp.path(), true).expect("search");
        assert!(!searched.items.is_empty());
        assert!(searched
            .items
            .iter()
            .any(|item| item.category == "image_video"));
        eprintln!("search image generation items={}", searched.items.len());
    }

    #[test]
    fn bundled_snapshot_is_available_instantly_and_merged_with_cache() {
        let temp = tempfile::TempDir::new().expect("temp dir");
        let bundled_path = temp.path().join("bundled.json");
        let cache_path = temp.path().join("cache.json");
        let bundled = build_payload(
            vec![
                repo("a/shared", 100, "Agent skill", &["agent-skills"]),
                repo("b/bundled", 50, "Design skill", &["design-skills"]),
            ],
            2,
            vec!["bundled".into()],
            vec![],
        );
        fs::write(&bundled_path, serde_json::to_string(&bundled).unwrap()).unwrap();

        let from_bundle = load_market(Some(&bundled_path), &cache_path);
        assert_eq!(from_bundle.items.len(), 2);
        assert_eq!(from_bundle.origin, "bundled");
        assert!(from_bundle.stale);

        let cache = build_payload(
            vec![
                repo("a/shared", 120, "Agent skill", &["agent-skills"]),
                repo("c/cached", 80, "Design skill", &["design-skills"]),
            ],
            2,
            vec!["cache".into()],
            vec![],
        );
        fs::write(&cache_path, serde_json::to_string(&cache).unwrap()).unwrap();

        let merged = load_market(Some(&bundled_path), &cache_path);
        let names: Vec<&str> = merged.items.iter().map(|item| item.repo.as_str()).collect();
        assert_eq!(names, vec!["a/shared", "c/cached", "b/bundled"]);
        assert_eq!(merged.items[0].stars, 120);
        assert!(!merged.stale);
        assert_eq!(merged.origin, "cache");
    }

    #[test]
    fn filter_market_searches_local_index_without_network() {
        let payload = build_payload(
            vec![
                repo("x/image-skill", 10, "Image generation skill", &["agent-skills"]),
                repo("y/review-skill", 9, "Code review skill", &["agent-skills"]),
            ],
            2,
            vec![],
            vec![],
        );
        let filtered = filter_market(&payload, "image");
        assert_eq!(filtered.items.len(), 1);
        assert_eq!(filtered.items[0].repo, "x/image-skill");
        assert!(filtered.warnings.is_empty());
        assert_eq!(filtered.origin, payload.origin);
        assert_eq!(filtered.stale, payload.stale);

        let payload = build_payload(
            vec![
                repo(
                    "api/endpoint-skill",
                    10,
                    "Build and review a REST API backend endpoint",
                    &["agent-skills"],
                ),
                repo(
                    "ui/design-skill",
                    20,
                    "Design a polished frontend interface",
                    &["agent-skills"],
                ),
            ],
            2,
            vec![],
            vec![],
        );
        let filtered = filter_market(&payload, "接口");
        assert_eq!(filtered.items.len(), 1);
        assert_eq!(filtered.items[0].repo, "api/endpoint-skill");
    }

    #[test]
    fn bundled_snapshot_is_complete_bilingual_and_searchable_locally() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../src-tauri/resources/market/skills-index.json");
        let payload = read_bundled_market(&path).expect("bundled market snapshot");
        assert!(payload.items.len() >= 700, "snapshot has too few repositories");
        assert!(payload
            .items
            .windows(2)
            .all(|pair| pair[0].stars >= pair[1].stars));
        assert!(payload.categories.iter().all(|category| category.count > 0));
        assert!(payload.items.iter().all(|item| {
            !item.description_en.trim().is_empty()
                && !item.description_zh.trim().is_empty()
                && !item.description_zh.contains("方向的 Agent 技能仓库")
        }));
        for query in ["接口", "代码审查", "生图", "小红书", "security"] {
            assert!(
                !filter_market(&payload, query).items.is_empty(),
                "query {query} should match the bundled index"
            );
        }
    }
}
