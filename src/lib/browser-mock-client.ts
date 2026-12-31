import { DEMO_CONTEXT_SNAPSHOT, DEMO_FILES, DEMO_PROJECT, DEFAULT_SETTINGS, createDemoHistory, createDemoSkills, type MockFile } from "./mock-data";
import type { CcClient, ExportFile, SaveSkillMetadata } from "./client";
import type {
  AppSettings,
  BootstrapPayload,
  Citation,
  ContextSnapshot,
  ForegroundProjectDetection,
  GenerateRequest,
  GenerateResult,
  GenerationRecord,
  HistoryFilter,
  InjectionResult,
  MarketCategory,
  MarketPayload,
  MarketSkill,
  OllamaDetection,
  ProjectContextCard,
  ProjectSummary,
  PromptSectionValue,
  ProviderConfig,
  ProviderTestResult,
  QualityScore,
  RemoteModel,
  SkillImportStage,
  SkillRecord,
  UsageBucket,
} from "./types";

const STORAGE_ONBOARDED = "cc.browser.onboarded";
const STORAGE_LOCALE = "cc.browser.locale";

const MARKET_CATEGORY_LABELS: Array<[string, string, string]> = [
  ["coding", "写代码", "Coding"],
  ["design", "UI 与设计", "Design & UI"],
  ["image_video", "生图与影音", "Image & Video"],
  ["writing_marketing", "写作与营销", "Writing & Marketing"],
  ["productivity", "效率与办公", "Productivity"],
  ["other", "其他", "Other"],
];

function marketFixture(): MarketPayload {
  const items: MarketSkill[] = [
    {
      id: "github:anthropics/skills",
      repo: "anthropics/skills",
      name: "skills",
      url: "https://github.com/anthropics/skills",
      descriptionZh: "Anthropic 官方 Agent Skills 仓库，提供文档、表格、演示文稿、PDF 等可复用技能与规范。",
      descriptionEn: "Anthropic's official Agent Skills repository with reusable skills for documents, spreadsheets, slides and PDFs.",
      stars: 213394,
      forks: 21339,
      language: "Markdown",
      topics: ["agent-skills"],
      category: "productivity",
      categoryZh: "效率与办公",
      categoryEn: "Productivity",
      access: "free",
      license: null,
      updatedAt: "2026-12-01T00:00:00Z",
      curated: true,
    },
    {
      id: "github:leonxlnx/taste-skill",
      repo: "Leonxlnx/taste-skill",
      name: "taste-skill",
      url: "https://github.com/Leonxlnx/taste-skill",
      descriptionZh: "给编程代理补上审美：艺术指导、参考图和浏览器实测，避免生成千篇一律的页面。",
      descriptionEn: "Gives coding agents taste through art direction, reference images and browser checks instead of generic AI pages.",
      stars: 134873,
      forks: 13487,
      language: "Markdown",
      topics: ["agent-skills", "ui-design", "design-system"],
      category: "design",
      categoryZh: "UI 与设计",
      categoryEn: "Design & UI",
      access: "free",
      license: "MIT",
      updatedAt: "2026-12-01T00:00:00Z",
      curated: true,
    },
    {
      id: "github:addyosmani/agent-skills",
      repo: "addyosmani/agent-skills",
      name: "agent-skills",
      url: "https://github.com/addyosmani/agent-skills",
      descriptionZh: "Addy Osmani 整理的生产级工程技能，覆盖规划、实现、测试与评审，适配 Claude Code、Codex、Cursor。",
      descriptionEn: "Production-grade engineering skills for AI coding agents, covering planning, implementation, testing and review.",
      stars: 127350,
      forks: 12735,
      language: "Markdown",
      topics: ["agent-skills", "code-review"],
      category: "coding",
      categoryZh: "写代码",
      categoryEn: "Coding",
      access: "free",
      license: "MIT",
      updatedAt: "2026-12-01T00:00:00Z",
      curated: true,
    },
    {
      id: "github:wuyoscar/gpt-image2-skill",
      repo: "wuyoscar/GPT-Image2-Skill",
      name: "GPT-Image2-Skill",
      url: "https://github.com/wuyoscar/GPT-Image2-Skill",
      descriptionZh: "GPT Image 2 系列提示词库与 Agent Skill/CLI，用于图像生成与编辑。",
      descriptionEn: "A GPT Image prompt gallery with an agent skill and CLI for image generation and editing.",
      stars: 6432,
      forks: 643,
      language: "Markdown",
      topics: ["agent-skills", "ai-image-prompts", "image-generation"],
      category: "image_video",
      categoryZh: "生图与影音",
      categoryEn: "Image & Video",
      access: "free",
      license: null,
      updatedAt: "2026-12-01T00:00:00Z",
      curated: true,
    },
    {
      id: "github:coreyhaines31/marketingskills",
      repo: "coreyhaines31/marketingskills",
      name: "marketingskills",
      url: "https://github.com/coreyhaines31/marketingskills",
      descriptionZh: "面向 Claude Code 等代理的营销技能：转化率优化、文案、SEO、分析和增长。",
      descriptionEn: "Marketing skills for Claude Code and AI agents: CRO, copywriting, SEO, analytics and growth.",
      stars: 69310,
      forks: 6931,
      language: "Markdown",
      topics: ["agent-skills", "marketing", "seo"],
      category: "writing_marketing",
      categoryZh: "写作与营销",
      categoryEn: "Writing & Marketing",
      access: "free",
      license: null,
      updatedAt: "2026-12-01T00:00:00Z",
      curated: true,
    },
  ];
  const categories: MarketCategory[] = MARKET_CATEGORY_LABELS.map(([key, labelZh, labelEn]) => ({
    key,
    labelZh,
    labelEn,
    count: items.filter((item) => item.category === key).length,
  }));
  return {
    items,
    fetchedAt: now(),
    scanned: items.length,
    categories,
    queries: [],
    warnings: [],
      stale: false,
      origin: "bundled",
  };
}

function id(prefix: string): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) {
    return `${prefix}-${crypto.randomUUID()}`;
  }
  return `${prefix}-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function now(): string {
  return new Date().toISOString();
}

export class BrowserMockClient implements CcClient {
  readonly mode = "browser" as const;
  private projects: ProjectSummary[] = [];
  private contexts = new Map<string, ContextSnapshot>();
  private skills: SkillRecord[];
  private history: GenerationRecord[];
  private providers: ProviderConfig[] = [];
  private settings: AppSettings = { ...DEFAULT_SETTINGS };
  private activeProjectId: string | null = null;
  private sessionKeys = new Map<string, string>();
  private ollamaModels: string[] = [];
  private agentCommand: string | null = null;

  constructor() {
    this.skills = createDemoSkills();
    this.history = createDemoHistory();
    this.resetDemo();
  }

  private resetDemo(): void {
    this.projects = [clone(DEMO_PROJECT)];
    this.contexts = new Map([[DEMO_PROJECT.id, clone(DEMO_CONTEXT_SNAPSHOT)]]);
    this.activeProjectId = DEMO_PROJECT.id;
  }

  private requireProject(projectId: string): ProjectSummary {
    const project = this.projects.find((item) => item.id === projectId);
    if (!project) throw new Error("Project not found.");
    return project;
  }

  async initialize(): Promise<BootstrapPayload> {
    if (typeof window !== "undefined") {
      const locale = window.localStorage.getItem(STORAGE_LOCALE);
      if (locale === "zh-CN" || locale === "en-US") {
        this.settings.locale = locale;
      }
      const params = new URLSearchParams(window.location.search);
      this.settings.onboardingComplete =
        params.get("demo") === "1" ||
        window.localStorage.getItem(STORAGE_ONBOARDED) === "1";
    }
    const active = this.projects.find((project) => project.id === this.activeProjectId) ?? null;
    return {
      mode: "browser",
      projects: clone(this.projects),
      activeProject: clone(active),
      context: active ? clone(this.contexts.get(active.id) ?? null) : null,
      skills: clone(this.skills),
      providers: clone(this.providers),
      history: clone(this.history),
      settings: clone(this.settings),
      targetTitle: active ? `Cursor - ${active.name}` : null,
    };
  }

  async registerProject(path: string, name?: string): Promise<ProjectSummary> {
    const trimmed = path.trim();
    if (!/^[A-Za-z]:\\|^\//.test(trimmed)) {
      throw new Error("Choose an absolute project folder.");
    }
    const existing = this.projects.find(
      (project) => project.canonicalPath.toLowerCase() === trimmed.toLowerCase(),
    );
    if (existing) {
      this.activeProjectId = existing.id;
      existing.lastOpenedAt = now();
      return clone(existing);
    }
    const derived = trimmed.split(/[\\/]/).filter(Boolean).at(-1) ?? "project";
    const project: ProjectSummary = {
      id: id("project"),
      name: name?.trim() || derived,
      canonicalPath: trimmed,
      pinned: false,
      lastOpenedAt: now(),
      indexGeneration: 1,
      exists: true,
    };
    this.projects.unshift(project);
    this.projects = this.projects
      .sort((left, right) => Number(right.pinned) - Number(left.pinned))
      .slice(0, 10);
    this.activeProjectId = project.id;
    const card = clone(DEMO_CONTEXT_SNAPSHOT);
    card.contextVersionId = id("ctx");
    card.card.projectPath = trimmed;
    card.card.scanId = id("scan");
    card.card.indexedAt = now();
    card.card.indexGeneration = 1;
    this.contexts.set(project.id, card);
    return clone(project);
  }

  async refreshProject(projectId: string): Promise<ContextSnapshot> {
    const project = this.requireProject(projectId);
    const snapshot = this.contexts.get(projectId) ?? clone(DEMO_CONTEXT_SNAPSHOT);
    project.indexGeneration += 1;
    project.lastOpenedAt = now();
    snapshot.contextVersionId = id("ctx");
    snapshot.card.projectPath = project.canonicalPath;
    snapshot.card.indexGeneration = project.indexGeneration;
    snapshot.card.scanId = id("scan");
    snapshot.card.indexedAt = now();
    this.contexts.set(projectId, snapshot);
    return clone(snapshot);
  }

  async getContext(projectId: string): Promise<ContextSnapshot | null> {
    const snapshot = this.contexts.get(projectId);
    return snapshot ? clone(snapshot) : null;
  }

  async saveContext(projectId: string, card: ProjectContextCard): Promise<void> {
    this.requireProject(projectId);
    const snapshot = this.contexts.get(projectId);
    if (!snapshot) throw new Error("No context card to edit.");
    snapshot.card = clone(card);
    this.contexts.set(projectId, snapshot);
  }

  async removeProject(projectId: string): Promise<void> {
    this.projects = this.projects.filter((project) => project.id !== projectId);
    this.contexts.delete(projectId);
    if (this.activeProjectId === projectId) {
      this.activeProjectId = this.projects[0]?.id ?? null;
    }
  }

  async setProjectPinned(projectId: string, pinned: boolean): Promise<void> {
    const project = this.requireProject(projectId);
    project.pinned = pinned;
    this.projects.sort(
      (left, right) =>
        Number(right.pinned) - Number(left.pinned) ||
        right.lastOpenedAt.localeCompare(left.lastOpenedAt),
    );
  }

  async touchProject(projectId: string): Promise<void> {
    const project = this.requireProject(projectId);
    project.lastOpenedAt = now();
    this.activeProjectId = projectId;
    this.projects.sort(
      (left, right) =>
        Number(right.pinned) - Number(left.pinned) ||
        right.lastOpenedAt.localeCompare(left.lastOpenedAt),
    );
  }

  async detectForegroundProject(): Promise<ForegroundProjectDetection> {
    if (!this.activeProjectId) {
      return { projectId: null, title: null, processName: null, reason: "No registered project matched." };
    }
    return {
      projectId: this.activeProjectId,
      title: `Cursor - ${this.requireProject(this.activeProjectId).name}`,
      processName: "Cursor.exe",
      reason: "Browser demo candidate; confirm before switching.",
    };
  }

  async generatePrompt(request: GenerateRequest): Promise<GenerateResult> {
    const original = request.originalRequest.trim();
    if (!original) throw new Error("Enter a short coding request first.");
    const project = this.projects.find(
      (item) => item.canonicalPath === request.projectPath,
    ) ?? this.requireProject(this.activeProjectId ?? this.projects[0]?.id ?? "");
    const snapshot = this.contexts.get(project.id) ?? clone(DEMO_CONTEXT_SNAPSHOT);
    const language = /[\u4e00-\u9fff]/.test(original) ? "zh" : "en";
    const zh = language === "zh";
    const citations = this.retrieve(original, request.topK, language);
    const selectedSkills = this.resolveSkills(
      original,
      request.skillIds,
      request.excludedSkillIds ?? [],
    );
    const locked = new Set(request.lockedSections);
    const isUi = /美化|样式|页面|界面|布局|视觉|登录页|组件|ui|style|layout|redesign|css/i.test(original);
    const isBug = /报错|错误|异常|崩溃|bug|error|exception|fix|修复|失败|401/i.test(original);
    const isApi = /接口|api|endpoint|route|controller|数据库|query|schema/i.test(original);
    const isTest = /测试|test|coverage|用例|spec/i.test(original);
    const bulletLimit = request.heat === "deep" ? 4 : request.heat === "quick" ? 2 : 3;

    const stack = [snapshot.card.techStack.framework, snapshot.card.techStack.language]
      .filter(Boolean)
      .join(" / ");
    const versions = Object.entries(snapshot.card.techStack.versions)
      .slice(0, 4)
      .map(([name, version]) => `${name} ${version}`)
      .join(zh ? "、" : ", ");
    const refs = citations
      .slice(0, 6)
      .map((citation) => `\`${citation.relativePath}:${citation.startLine}-${citation.endLine}\``)
      .join(zh ? "、" : ", ");
    const ruleLine = snapshot.card.rules[0]
      ? zh
        ? `项目规则 \`${snapshot.card.rules[0].file}\`：${snapshot.card.rules[0].summary}`
        : `Project rule \`${snapshot.card.rules[0].file}\`: ${snapshot.card.rules[0].summary}`
      : "";

    const goal = zh
      ? `在不破坏现有功能的前提下，${original}，并交付可验证、可复现的结果。`
      : `Without breaking existing behavior, ${original.replace(/[.!?]+$/, "")}, and deliver a verifiable result.`;
    const backgroundLines = [
      zh
        ? `项目栈：${stack || "尚未识别"}${versions ? `（${versions}）` : ""}。包管理器：${snapshot.card.techStack.packageManager || "未识别"}。`
        : `Project stack: ${stack || "not detected"}${versions ? ` (${versions})` : ""}. Package manager: ${snapshot.card.techStack.packageManager || "not detected"}.`,
      zh
        ? `仓库命令：测试 \`${snapshot.card.commands.test}\`，构建 \`${snapshot.card.commands.build}\`。`
        : `Repository commands: test \`${snapshot.card.commands.test}\`, build \`${snapshot.card.commands.build}\`.`,
      ruleLine,
      citations.length
        ? zh
          ? `相关文件：${refs}。`
          : `Relevant files: ${refs}.`
        : zh
          ? "关键词检索未命中直接相关文件，需先从目录和入口文件定位真实范围。"
          : "Keyword retrieval found no directly relevant file; locate the scope from the directory and entry points.",
      zh
        ? `当前分支 \`${snapshot.card.gitStatus.branch}\`，${snapshot.card.gitStatus.dirtyFiles.length} 个未提交文件。`
        : `Current branch \`${snapshot.card.gitStatus.branch}\` with ${snapshot.card.gitStatus.dirtyFiles.length} dirty files.`,
    ].filter(Boolean);

    let requirements: string[];
    if (isUi) {
      requirements = zh
        ? [
            "先阅读相关页面、样式与共用组件，沿用现有设计令牌和层级，不另起一套设计系统。",
            "保留字段、校验规则、路由和提交契约，重做视觉层级、间距、排版和反馈状态。",
            "补齐桌面与窄屏布局、键盘焦点、加载/空/错误状态和 prefers-reduced-motion 处理。",
            "不修改与需求无关的全局主题、认证接口或运行时依赖。",
          ]
        : [
            "Read the related page, styles, and shared components; reuse existing design tokens and hierarchy.",
            "Preserve fields, validation, routes, and submission contracts while improving hierarchy, spacing, typography, and feedback.",
            "Cover desktop and narrow layouts, keyboard focus, loading/empty/error states, and prefers-reduced-motion.",
            "Do not change unrelated global themes, authentication contracts, or runtime dependencies.",
          ];
    } else if (isBug) {
      requirements = zh
        ? [
            "先稳定复现问题，记录原始错误、触发步骤、环境与退出码；复现失败时先解决复现问题。",
            "从调用链和最近改动定位根因，说明最小修复为什么有效，不吞掉错误。",
            "修复后先跑最窄回归，再覆盖相邻契约与边界输入。",
            "只修改与根因直接相关的文件，保留无关行为和接口兼容性。",
          ]
        : [
            "Reproduce the failure first; record the original error, steps, environment, and exit code.",
            "Locate the root cause from the call path and recent changes; explain why the minimal fix works without swallowing errors.",
            "Run the narrowest regression, then cover adjacent contracts and boundaries.",
            "Change only root-cause files and preserve unrelated behavior and API compatibility.",
          ];
    } else if (isApi) {
      requirements = zh
        ? [
            "先确认接口契约、调用方和错误模型，保持字段名、状态码和兼容性。",
            "补齐输入校验、失败处理、授权边界和可观察错误，不泄露凭据。",
            "覆盖成功、失败、边界和回归场景，附请求、响应与状态码证据。",
            "涉及数据变更时提供迁移与回滚，保持参数化查询和输出编码。",
          ]
        : [
            "Confirm the API contract, callers, and error model; preserve field names, status codes, and compatibility.",
            "Add validation, failure handling, authorization boundaries, and observable errors without leaking credentials.",
            "Cover success, failure, boundaries, and regressions with request, response, and status evidence.",
            "For data changes, include migration and rollback steps and keep parameterized queries and output encoding.",
          ];
    } else if (isTest) {
      requirements = zh
        ? [
            "先识别现有测试框架、命令和可测试边界，不引入不必要的测试依赖。",
            "为关键分支与边界补测试，测试名称说明断言，失败信息指出原因。",
            "隔离网络、时钟和随机性，只在关键路径保留端到端测试。",
            "展示失败前/后或分支证据，并保持既有测试通过。",
          ]
        : [
            "Identify the current framework, command, and seams without adding unnecessary test dependencies.",
            "Add tests for critical branches and boundaries; names state assertions and failures state causes.",
            "Isolate network, clock, and randomness; keep end-to-end tests focused on critical paths.",
            "Show failing-before/passing-after or branch evidence and keep existing tests green.",
          ];
    } else {
      requirements = zh
        ? [
            "先读取相关实现、规则与调用方，明确输入、输出和不可破坏的现有契约。",
            "拆成可独立验证的小改动，优先复用现有组件、服务与工具。",
            "补齐错误路径、边界、兼容性与回归验证，不顺手扩大重构范围。",
            "完成后逐条对应需求给出改动位置与验证证据。",
          ]
        : [
            "Read the relevant implementation, rules, and callers; clarify inputs, outputs, and existing contracts.",
            "Split the work into independently verifiable changes and reuse existing components and services.",
            "Cover error paths, boundaries, compatibility, and regressions without opportunistic refactoring.",
            "Map every requirement to changed locations and verification evidence.",
          ];
    }
    requirements = requirements.slice(0, bulletLimit);
    if (selectedSkills.length) {
      const instructions = selectedSkills
        .slice(0, 3)
        .map((skill) => `${skill.name}：${skill.instruction}`)
        .join("；");
      requirements.push(zh ? `按顺序应用丹方补充：${instructions}` : `Apply recipes in order: ${instructions}`);
    }

    const citedPaths = citations.slice(0, 6).map((citation) => `\`${citation.relativePath}\``);
    const constraints = zh
      ? [
          citedPaths.length
            ? `优先只修改与需求直接相关的文件：${citedPaths.join("、")}；扩大范围前先说明并征得同意。`
            : "不得凭空猜测文件路径；先从真实目录和入口文件定位范围。",
          "不要读取、输出或提交 .env、密钥、Token、密码；不得把真实凭据写入提示词、日志或历史。",
          "不执行未获明确确认的命令；不自动发送回车或提交代码。",
          "除非需求明确要求并说明理由，否则不新增运行时依赖，不改动无关模块、路由和全局配置。",
        ]
      : [
          citedPaths.length
            ? `Limit changes to directly relevant files: ${citedPaths.join(", ")}; explain and confirm before expanding scope.`
            : "Do not invent paths; locate the scope from the real tree and entry files first.",
          "Never read, output, or commit .env files, keys, tokens, or passwords.",
          "Do not run unconfirmed commands, auto-send Enter, or commit code.",
          "Do not add runtime dependencies or change unrelated modules, routes, and global configuration without explicit justification.",
        ];
    if (request.heat !== "quick") {
      constraints.push(
        zh
          ? "任何命令、范围扩张或新增依赖在执行前必须取得明确确认，并保持公共接口与相邻模块兼容。"
          : "Obtain explicit confirmation before commands, scope expansion, or dependencies, and preserve public interfaces and adjacent modules.",
      );
    }
    if (request.heat === "quick") constraints.pop();

    const acceptance = zh
      ? [
          `- [ ] 运行 \`${snapshot.card.commands.test}\`，附退出码、通过/失败统计与原始输出。`,
          `- [ ] 运行 \`${snapshot.card.commands.build}\`，确认没有新增错误或警告。`,
          isUi
            ? "- [ ] 在 1440px 与 390px 视口验证无横向溢出、遮挡或不可用焦点；附截图或录屏。"
            : isBug
              ? "- [ ] 按原始步骤复现，确认旧错误消失且相邻场景没有回归；附前后输出。"
              : "- [ ] 逐条核对需求范围、错误路径与兼容性，附输出、截图或录屏。",
          "- [ ] 列出真实改动文件、未验证项及复现命令；不接受口头“已完成”。",
        ]
      : [
          `- [ ] Run \`${snapshot.card.commands.test}\` and attach exit code, pass/fail counts, and raw output.`,
          `- [ ] Run \`${snapshot.card.commands.build}\` and confirm no new errors or warnings.`,
          isUi
            ? "- [ ] Check 1440px and 390px viewports for overflow, clipping, and usable focus; attach screenshots or a recording."
            : "- [ ] Verify scope, error paths, and compatibility against each requirement with concrete evidence.",
          "- [ ] List changed files, unverified items, and reproduction commands; verbal completion is not enough.",
        ];
    if (request.heat === "quick") acceptance.splice(2, 1);

    const workflow = zh
      ? [
          "先复述你对目标、范围和不可破坏契约的理解，再开始改动。",
          "信息不足时每次只问一个最关键的问题；能从代码中确认的事实不反问。",
          "先读目标文件和项目规则，再做小而准的改动，避免顺手重构。",
          "完成后按验收项逐条报告：改了什么、运行了什么、看到什么、还有什么未验证。",
        ]
      : [
          "Restate the goal, scope, and contracts that must not break before editing.",
          "If information is missing, ask one critical question at a time.",
          "Read target files and rules first; make small, precise changes.",
          "Report what changed, which commands ran, what output was observed, and what remains unverified.",
        ];

    const titlesZh = ["目标", "背景与现状", "具体要求", "约束与边界", "验收标准", "工作方式"];
    const titlesEn = [
      "Goal",
      "Background and Current State",
      "Requirements",
      "Constraints and Boundaries",
      "Acceptance Criteria",
      "Working Agreement",
    ];
    const keys: PromptSectionValue["key"][] = [
      "goal",
      "background",
      "requirements",
      "constraints",
      "acceptance",
      "workflow",
    ];
    const bodies = [
      goal,
      backgroundLines.join("\n"),
      requirements.map((line, index) => `${index + 1}. ${line}`).join("\n"),
      constraints.map((line) => `- ${line}`).join("\n"),
      acceptance.join("\n"),
      workflow.map((line) => `- ${line}`).join("\n"),
    ];
    const sections: PromptSectionValue[] = keys.map((key, index) => {
      const isLocked = locked.has(key);
      const edited = request.editedSections[key];
      return {
        key,
        title: zh ? titlesZh[index] : titlesEn[index],
        body: isLocked && edited?.trim() ? edited : bodies[index],
        locked: isLocked,
      };
    });

    const score = this.score(sections, citations, request.heat);
    const prompt = sections
      .map((section, index) => `## ${index + 1}. ${section.title}\n\n${section.body}`)
      .join("\n\n") + "\n";
    const result: GenerateResult = {
      generationId: id("generation"),
      prompt,
      sections,
      score,
      citations,
      redactions: clone(snapshot.redactions.slice(0, 2)),
      usage: {
        kind: "offline",
        inputTokens: 0,
        outputTokens: 0,
        estimatedCost: null,
        currency: null,
        latencyMs: 34,
      },
      warnings: [
        ...(citations.length ? [] : ["No directly relevant files were retrieved."]),
        ...(request.heat === "quick" ? ["Quick mode skips full completion; use Standard or Deep to fill gaps."] : []),
      ],
      changeNotes:
        request.heat === "deep"
          ? zh
            ? ["补充了显式确认与兼容性边界", "补齐了可勾选验收证据", "加入了改动说明"]
            : ["Added confirmation and compatibility boundaries", "Completed checklist evidence", "Included change notes"]
          : [],
    };

    this.history.unshift({
      id: result.generationId,
      projectId: project.id,
      projectName: project.name,
      originalRequest: original,
      promptText: result.prompt,
      heat: request.heat,
      modelLabel: null,
      usageKind: "offline",
      inputTokens: 0,
      outputTokens: 0,
      latencyMs: result.usage.latencyMs,
      estimatedCost: null,
      createdAt: now(),
      favorite: false,
      sections: clone(result.sections),
    });
    return result;
  }

  private retrieve(query: string, topK: number, language: "zh" | "en"): Citation[] {
    const lower = query.toLowerCase();
    const terms = lower.split(/[^a-z0-9\u4e00-\u9fff]+/).filter((term) => term.length >= 2);
    const expansions: Array<[RegExp, string[]]> = [
      [/美化|样式|页面|界面|ui|style|beaut/i, ["login", "style", "css", "ui", "page"]],
      [/登录|login|sign/i, ["login", "auth", "session"]],
      [/测试|test|spec/i, ["test", "验证"]],
      [/报错|错误|401|error|bug|fix|修复/i, ["auth", "401", "session"]],
      [/接口|api|endpoint/i, ["api", "auth"]],
    ];
    for (const [pattern, values] of expansions) {
      if (pattern.test(lower)) terms.push(...values);
    }
    const uniqueTerms = [...new Set(terms)];
    const scored = DEMO_FILES.map((file, index) => {
      let score = 0;
      for (const term of uniqueTerms) {
        if (file.relativePath.toLowerCase().includes(term)) score += 6;
        if (file.symbol.toLowerCase().includes(term)) score += 4;
        if (file.keywords.some((keyword) => keyword.toLowerCase().includes(term))) score += 3;
        if (file.excerpt.toLowerCase().includes(term)) score += 1;
      }
      return { file, score, index };
    }).filter((entry) => entry.score > 0);
    scored.sort((left, right) => right.score - left.score || left.index - right.index);
    return scored.slice(0, Math.max(1, Math.min(topK, 8))).map(({ file, score }) => ({
      relativePath: file.relativePath,
      startLine: file.startLine,
      endLine: file.endLine,
      symbol: file.symbol,
      excerpt: this.localizeCitations(file, language),
      score: Math.min(0.99, Math.round((0.55 + score / 20) * 100) / 100),
    }));
  }

  private localizeCitations(file: MockFile, _language: "zh" | "en"): string {
    return file.excerpt;
  }

  private resolveSkills(
    request: string,
    manualIds: string[],
    excludedIds: string[],
  ): SkillRecord[] {
    const lower = request.toLowerCase();
    const selected: SkillRecord[] = [];
    const seen = new Set<string>();
    const manualSet = new Set(manualIds);
    const excluded = new Set(
      excludedIds.filter((skillId) => !manualSet.has(skillId)),
    );
    const available = this.skills.filter(
      (skill) => skill.enabled && !excluded.has(skill.id),
    );
    const manual = [...manualSet]
      .map((skillId) => available.find((skill) => skill.id === skillId))
      .filter((skill): skill is SkillRecord => Boolean(skill))
      .sort((left, right) => left.priority - right.priority);
    for (const skill of manual) {
      if (!seen.has(skill.id)) {
        selected.push(skill);
        seen.add(skill.id);
      }
    }
    const fallback = available.find((skill) => skill.id === "builtin-pstack");
    if (fallback && !seen.has(fallback.id)) {
      selected.push(fallback);
      seen.add(fallback.id);
    }
    const automatic = available
      .filter((skill) => !seen.has(skill.id))
      .filter((skill) => skill.triggers.some((trigger) => lower.includes(trigger.toLowerCase())))
      .sort((left, right) => left.priority - right.priority);
    for (const skill of automatic) {
      if (!seen.has(skill.id)) {
        selected.push(skill);
        seen.add(skill.id);
      }
    }
    return selected;
  }

  private score(
    sections: PromptSectionValue[],
    citations: Citation[],
    heat: GenerateRequest["heat"],
  ): QualityScore {
    const body = (key: string) => sections.find((section) => section.key === key)?.body ?? "";
    const constraints = body("constraints");
    const acceptance = body("acceptance");
    const goalClarity = body("goal").length > 24 ? 9 : 7;
    const contextSufficiency = citations.length >= 3 ? 9 : citations.length ? 8 : 5;
    const constraintCompleteness = /确认/.test(constraints) && /兼容/.test(constraints) ? 8 : 7;
    const acceptanceTestability =
      /- \[ \]/.test(acceptance) && /输出/.test(acceptance) && /截图|录屏/.test(acceptance)
        ? heat === "deep"
          ? 9
          : 8
        : 7;
    const missing: string[] = [];
    if (goalClarity < 8) missing.push("目标还缺少可验证的完成状态");
    if (contextSufficiency < 8) missing.push("没有检索到真实相关文件，需要先定位项目入口");
    if (constraintCompleteness < 8) missing.push("约束还没有写明修改范围、依赖边界或兼容要求");
    if (acceptanceTestability < 8) missing.push("验收项还缺少命令、测试输出或截图等可核验证据");
    return {
      goalClarity,
      contextSufficiency,
      constraintCompleteness,
      acceptanceTestability,
      total: goalClarity + contextSufficiency + constraintCompleteness + acceptanceTestability,
      missing,
    };
  }

  async setSkillEnabled(skillId: string, enabled: boolean): Promise<void> {
    const skill = this.skills.find((item) => item.id === skillId);
    if (!skill) throw new Error("Skill not found.");
    skill.enabled = enabled;
  }

  async deleteSkill(skillId: string): Promise<void> {
    const skill = this.skills.find((item) => item.id === skillId);
    if (!skill) throw new Error("Skill not found.");
    if (skill.builtin) throw new Error("Built-in recipes can only be disabled.");
    this.skills = this.skills.filter((item) => item.id !== skillId);
  }

  async reorderSkills(orderedIds: string[]): Promise<void> {
    if (
      orderedIds.length !== this.skills.length ||
      new Set(orderedIds).size !== this.skills.length ||
      orderedIds.some((skillId) => !this.skills.some((skill) => skill.id === skillId))
    ) {
      throw new Error("Skill order must contain every skill exactly once.");
    }
    this.skills = orderedIds.map((skillId, index) => ({
      ...this.skills.find((skill) => skill.id === skillId)!,
      priority: (index + 1) * 10,
    }));
  }

  async saveGenerationAsSkill(
    generationId: string,
    metadata: SaveSkillMetadata,
  ): Promise<string> {
    const record = this.history.find((item) => item.id === generationId);
    if (!record) throw new Error("History record not found.");
    if (!metadata.name.trim()) throw new Error("Recipe name is required.");
    const skillId = id("local");
    this.skills.push({
      id: skillId,
      name: metadata.name.trim(),
      description: metadata.description.trim(),
      triggers: metadata.triggers,
      scenarios: metadata.scenarios,
      instruction: record.promptText.slice(0, 12_000),
      source: `local:${generationId}`,
      sourceRevision: null,
      license: "UserProvided",
      version: "1.0.0",
      enabled: true,
      priority: 200,
      builtin: false,
      contentHash: `local-${record.id}`,
    });
    return skillId;
  }

  async importSkillFolder(_path: string): Promise<SkillRecord> {
    throw new Error("Local folder import requires the desktop host.");
  }

  async importSkillGithub(
    _url: string,
    _revision?: string,
    _prefer?: string,
    _onProgress?: (stage: SkillImportStage) => void,
  ): Promise<SkillRecord> {
    throw new Error("GitHub import requires the desktop host.");
  }

  async saveProvider(provider: ProviderConfig, apiKey?: string): Promise<ProviderConfig> {
    if (provider.baseUrl && !/^https:\/\//.test(provider.baseUrl) && !/^http:\/\/(127\.0\.0\.1|localhost)(:|\/|$)/.test(provider.baseUrl)) {
      throw new Error("Use HTTPS, or localhost HTTP only for Ollama.");
    }
    const existing = this.providers.find((item) => item.id === provider.id);
    const saved: ProviderConfig = {
      ...provider,
      id: provider.id || id("provider"),
      keyringAccount: provider.kind === "ollama" ? null : provider.keyringAccount ?? id("key"),
      createdAt: existing?.createdAt ?? provider.createdAt ?? now(),
      hasKey:
        provider.kind === "ollama"
          ? false
          : Boolean(apiKey?.trim()) || Boolean(existing?.hasKey) || this.sessionKeys.has(provider.id),
    };
    if (apiKey?.trim()) {
      this.sessionKeys.set(saved.id, apiKey.trim());
    }
    this.providers = this.providers.filter((item) => item.id !== saved.id);
    this.providers.push(saved);
    this.providers.sort((left, right) => left.priority - right.priority);
    return clone(saved);
  }

  async deleteProvider(providerId: string): Promise<void> {
    this.providers = this.providers.filter((item) => item.id !== providerId);
    this.sessionKeys.delete(providerId);
  }

  async detectOllama(): Promise<OllamaDetection> {
    this.ollamaModels = ["qwen2.5-coder:7b", "llama3.2:3b"];
    return {
      available: true,
      models: [...this.ollamaModels],
      message: "Browser demo detected a local Ollama fixture. The desktop host probes 127.0.0.1:11434.",
    };
  }

  async listProviderModels(
    _kind: string,
    baseUrl: string,
    _apiKey?: string,
  ): Promise<RemoteModel[]> {
    if (/127\.0\.0\.1:3425|localhost:3425/.test(baseUrl)) {
      return [
        {
          id: "auto/glm-5.3-flash",
          displayName: "GLM-5.3-Flash",
          inputCostPerMillion: 0.11952,
          outputCostPerMillion: 0.41831,
          currency: "USD",
        },
        {
          id: "auto/gpt-6-sol",
          displayName: "GPT-6 Sol",
          inputCostPerMillion: 2,
          outputCostPerMillion: 10,
          currency: "USD",
        },
      ];
    }
    throw new Error("Browser demo only provides a local Magpie model fixture.");
  }

  async testProvider(providerId: string): Promise<ProviderTestResult> {
    const provider = this.providers.find((item) => item.id === providerId);
    if (!provider) return { ok: false, message: "Provider not found." };
    if (provider.kind === "ollama") {
      return this.ollamaModels.length
        ? { ok: true, message: "Local Ollama fixture is ready." }
        : { ok: false, message: "Detect local Ollama first." };
    }
    return {
      ok: false,
      message: "Connection tests are sent by the desktop host. Browser demo never sends your API key.",
    };
  }

  async searchHistory(filter: HistoryFilter): Promise<GenerationRecord[]> {
    const query = filter.query.trim().toLowerCase();
    return clone(
      this.history
        .filter((record) => !filter.favoriteOnly || record.favorite)
        .filter((record) => !filter.projectId || record.projectId === filter.projectId)
        .filter((record) =>
          !filter.model
            ? true
            : filter.model === "__offline__"
              ? !record.modelLabel
              : record.modelLabel === filter.model,
        )
        .filter((record) => !filter.heat || record.heat === filter.heat)
        .filter((record) => !filter.from || record.createdAt.slice(0, 10) >= filter.from)
        .filter((record) => !filter.to || record.createdAt.slice(0, 10) <= filter.to)
        .filter(
          (record) =>
            !query ||
            record.originalRequest.toLowerCase().includes(query) ||
            record.promptText.toLowerCase().includes(query),
        )
        .slice(filter.offset, filter.offset + filter.limit),
    );
  }

  async getGeneration(idValue: string): Promise<GenerationRecord> {
    const record = this.history.find((item) => item.id === idValue);
    if (!record) throw new Error("History record not found.");
    return clone(record);
  }

  async toggleFavorite(idValue: string): Promise<boolean> {
    const record = this.history.find((item) => item.id === idValue);
    if (!record) throw new Error("History record not found.");
    record.favorite = !record.favorite;
    return record.favorite;
  }

  async deleteGeneration(idValue: string): Promise<void> {
    this.history = this.history.filter((item) => item.id !== idValue);
  }

  async updateGeneration(
    idValue: string,
    promptText: string,
    sections: PromptSectionValue[],
  ): Promise<void> {
    const record = this.history.find((item) => item.id === idValue);
    if (!record) throw new Error("History record not found.");
    record.promptText = promptText;
    record.sections = clone(sections);
  }

  async exportGeneration(idValue: string, format: "markdown" | "json"): Promise<ExportFile> {
    const record = await this.getGeneration(idValue);
    const filename = `codecauldron-${idValue}.${format === "markdown" ? "md" : "json"}`;
    if (format === "markdown") {
      return {
        filename,
        content: `# ${record.originalRequest}\n\n- Project: ${record.projectName}\n- Heat: ${record.heat}\n- Model: ${record.modelLabel ?? "offline"}\n- Created: ${record.createdAt}\n\n${record.promptText}\n`,
        cancelled: false,
      };
    }
    return {
      filename,
      content: JSON.stringify(
        {
          schemaVersion: 1,
          id: record.id,
          project: record.projectName,
          originalRequest: record.originalRequest,
          prompt: record.promptText,
          heat: record.heat,
          model: record.modelLabel,
          usageKind: record.usageKind,
          createdAt: record.createdAt,
          favorite: record.favorite,
          sections: record.sections,
        },
        null,
        2,
      ),
      cancelled: false,
    };
  }

  async usageSummary(
    from: string | null,
    to: string | null,
    groupBy: "day" | "model",
  ): Promise<UsageBucket[]> {
    const entries = this.history.filter(
      (record) =>
        record.usageKind !== "offline" &&
        (!from || record.createdAt.slice(0, 10) >= from) &&
        (!to || record.createdAt.slice(0, 10) <= to),
    );
    const buckets = new Map<string, UsageBucket>();
    for (const record of entries) {
      const model = record.modelLabel ?? "unknown";
      const bucket = groupBy === "day" ? record.createdAt.slice(0, 10) : model;
      const key = `${bucket}\u0000${model}`;
      const existing = buckets.get(key);
      if (existing) {
        existing.requests += 1;
        existing.successes += 1;
        existing.inputTokens += record.inputTokens;
        existing.outputTokens += record.outputTokens;
        existing.averageDurationMs = record.latencyMs;
        existing.estimatedCost =
          existing.estimatedCost == null && record.estimatedCost == null
            ? null
            : (existing.estimatedCost ?? 0) + (record.estimatedCost ?? 0);
      } else {
        buckets.set(key, {
          bucket,
          modelLabel: model,
          requests: 1,
          successes: 1,
          inputTokens: record.inputTokens,
          outputTokens: record.outputTokens,
          averageDurationMs: record.latencyMs,
          estimatedCost: record.estimatedCost ?? null,
        });
      }
    }
    return [...buckets.values()];
  }

  async getSetting(key: string): Promise<string | null> {
    if (key === "locale") return this.settings.locale;
    if (key === "topK") return String(this.settings.topK);
    if (key === "onboardingComplete") return String(this.settings.onboardingComplete);
    return null;
  }

  async setSetting(key: string, value: string): Promise<void> {
    if (key === "locale" && (value === "zh-CN" || value === "en-US")) {
      this.settings.locale = value;
      window.localStorage.setItem(STORAGE_LOCALE, value);
    } else if (key === "topK") {
      this.settings.topK = Number(value) || 8;
    } else if (key === "onboardingComplete") {
      this.settings.onboardingComplete = value === "true";
      window.localStorage.setItem(STORAGE_ONBOARDED, value === "true" ? "1" : "0");
    }
  }

  async saveSettings(settings: AppSettings): Promise<void> {
    this.settings = clone(settings);
    window.localStorage.setItem(STORAGE_LOCALE, settings.locale);
    window.localStorage.setItem(STORAGE_ONBOARDED, settings.onboardingComplete ? "1" : "0");
  }

  async hideWindow(): Promise<void> {
  }

  async showOrbWindow(): Promise<void> {
  }

  async transcribeAudio(_wavBase64: string): Promise<import("./types").SpeechResult> {
    throw {
      code: "SPEECH_UNAVAILABLE",
      message: "离线语音识别只在 CodeCauldron 桌面应用中可用",
    };
  }

  async listMarketSkills(_refresh: boolean): Promise<MarketPayload> {
    return clone(marketFixture());
  }

  async searchMarketSkills(query: string, _refresh: boolean): Promise<MarketPayload> {
    const base = marketFixture();
    const needle = query.trim().toLowerCase();
    if (!needle) return clone(base);
    const items = base.items.filter((item) =>
      [item.repo, item.descriptionEn, item.descriptionZh, ...item.topics]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
    return {
      ...clone(base),
      items,
      categories: base.categories.map((category) => ({
        ...category,
        count: items.filter((item) => item.category === category.key).length,
      })),
    };
  }

  async openExternalUrl(url: string): Promise<void> {
    window.open(url, "_blank", "noopener,noreferrer");
  }

  async addSkillTriggers(skillId: string, triggers: string[]): Promise<SkillRecord> {
    const skill = this.skills.find((item) => item.id === skillId);
    if (!skill) throw new Error("Skill not found.");
    const merged = [...skill.triggers];
    for (const trigger of triggers) {
      const cleaned = trigger.trim();
      if (cleaned.length >= 2 && !merged.some((item) => item.toLowerCase() === cleaned.toLowerCase())) {
        merged.push(cleaned);
      }
    }
    skill.triggers = merged.slice(0, 24);
    return clone(skill);
  }

  async copyText(text: string): Promise<boolean> {
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
        return true;
      }
    } catch {
      return false;
    }
    return false;
  }

  async injectPrompt(_text: string): Promise<InjectionResult> {
    return {
      outcome: "fallback",
      message: "Browser demo cannot paste into another window; the desktop host will try and copy on failure.",
    };
  }

  async previewAgentCommand(_prompt: string): Promise<never> {
    throw new Error("Local Agent execution requires the desktop host.");
  }

  async runAgent(_requestId: string, _digest: string): Promise<never> {
    throw new Error("Local Agent execution requires the desktop host.");
  }

  async cancelAgent(_requestId: string): Promise<boolean> {
    return false;
  }

  async clearAllData(): Promise<void> {
    this.projects = [];
    this.contexts.clear();
    this.history = [];
    this.providers = [];
    this.activeProjectId = null;
    this.skills = createDemoSkills();
  }
}

