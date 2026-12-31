import type {
  AppSettings,
  ContextSnapshot,
  GenerationRecord,
  PromptSectionValue,
  ProjectContextCard,
  ProjectSummary,
  SkillRecord,
} from "./types";

export const DEMO_PROJECT: ProjectSummary = {
  id: "demo-shop-web",
  name: "shop-web",
  canonicalPath: "D:\\work\\shop-web",
  pinned: true,
  lastOpenedAt: "2026-12-29T09:42:00.000Z",
  indexGeneration: 3,
  exists: true,
};

export const DEMO_CONTEXT_CARD: ProjectContextCard = {
  projectPath: DEMO_PROJECT.canonicalPath,
  techStack: {
    language: "TypeScript",
    framework: "React",
    versions: { react: "^19.1.0", typescript: "^5.9.0", vite: "^7.2.0", vitest: "^3.2.0" },
    packageManager: "pnpm",
  },
  commands: {
    install: "pnpm install",
    dev: "pnpm dev",
    build: "pnpm build",
    test: "pnpm test",
    lint: "pnpm lint",
  },
  rules: [
    {
      file: "AGENTS.md",
      summary: "Keep changes small. Preserve authentication contracts. Use existing design tokens. Add accessible names and keyboard focus.",
    },
    {
      file: "README.md",
      summary: "Shop Web storefront. Run pnpm dev at http://localhost:5173. Screenshots are required for visual changes.",
    },
  ],
  gitStatus: {
    branch: "main",
    recentCommits: [
      { hash: "8c41e2a", summary: "feat(auth): add password reset form", time: "2026-12-29T07:05:00Z" },
      { hash: "d2a910f", summary: "refactor(login): extract validation helpers", time: "2026-12-28T11:42:00Z" },
      { hash: "11f02c8", summary: "chore: upgrade vite and vitest", time: "2026-12-26T09:17:00Z" },
    ],
    dirtyFiles: [
      "src/pages/Login/LoginPage.tsx",
      "src/pages/Login/login.module.css",
      "src/pages/Login/LoginPage.test.tsx",
      "src/styles/tokens.css",
    ],
    diffSummary: "4 files changed, 86 insertions(+), 24 deletions(-)",
  },
  directoryDigest:
    "src/ 86 files (TypeScript, CSS)\nsrc/pages/Login/ 4 files (TypeScript, CSS)\nsrc/api/ 9 files (TypeScript)\nsrc/styles/ 3 files (CSS)\ntests/ 12 files (TypeScript)",
  keyFiles: [
    "package.json",
    "AGENTS.md",
    "README.md",
    "src/pages/Login/LoginPage.tsx",
    "src/pages/Login/login.module.css",
    "src/pages/Login/LoginPage.test.tsx",
    "src/styles/tokens.css",
    "src/api/auth.ts",
  ],
  symbols: [
    { name: "LoginPage", kind: "function", file: "src/pages/Login/LoginPage.tsx", line: 18 },
    { name: "LoginForm", kind: "interface", file: "src/pages/Login/LoginPage.tsx", line: 6 },
    { name: "validateLogin", kind: "function", file: "src/pages/Login/validation.ts", line: 4 },
    { name: "signIn", kind: "function", file: "src/api/auth.ts", line: 12 },
    { name: "useSession", kind: "function", file: "src/session/useSession.ts", line: 9 },
    { name: "tokens", kind: "type", file: "src/styles/tokens.css", line: 1 },
  ],
  indexedAt: "2026-12-29T10:18:21.000Z",
  indexVersion: 1,
  indexGeneration: 3,
  scanId: "2dd1e1c0-5f55-4d46-9800-4d5e198e38c5",
  scanStats: { seen: 128, indexed: 122, skipped: 6, bytes: 486_120, truncated: false },
  issues: [],
};

export const DEMO_CONTEXT_SNAPSHOT: ContextSnapshot = {
  contextVersionId: "ctx-demo-3",
  card: DEMO_CONTEXT_CARD,
  redactions: [
    {
      relativePath: ".env.local",
      line: 0,
      kind: "env",
      placeholder: "«REDACTED:ENV»",
    },
    {
      relativePath: "src/config.ts",
      line: 14,
      kind: "secret",
      placeholder: "«REDACTED:SECRET»",
    },
  ],
};

export const DEFAULT_SETTINGS: AppSettings = {
  locale: "zh-CN",
  shortcuts: {
    summon: "Alt+E",
    quick: "Alt+1",
    standard: "Alt+2",
    deep: "Alt+3",
    copy: "Alt+C",
    inject: "Alt+Enter",
    close: "Esc",
  },
  topK: 8,
  onboardingComplete: false,
  agentCommand: null,
};

export function createDemoSkills(): SkillRecord[] {
  return [
    {
      id: "builtin-pstack",
      name: "土豆姐 pstack",
      description: "默认主丹方：做深不做大，先复述目标，再一次只问一个关键问题。",
      triggers: ["默认", "需求", "实现", "开发"],
      scenarios: ["通用编程", "需求澄清"],
      instruction:
        "把问题做深而不是把范围做大；先用更准确的专家词汇重述问题；先用自己的话复述目标并对齐；信息不足时每次只问一个关键问题；验收必须给出可复现的证据。",
      source: "Lauren Tan (@poteto), cursor/plugins",
      license: "MIT",
      version: "1.0.0",
      enabled: true,
      priority: 10,
      builtin: true,
      contentHash: "demo-pstack",
    },
    {
      id: "builtin-ui-taste",
      name: "UI 审美丹方",
      description: "页面美化时注入层级、留白、字体、动效克制和响应式约束。",
      triggers: ["美化", "样式", "页面", "界面", "布局", "视觉", "ui", "css"],
      scenarios: ["前端视觉", "页面美化"],
      instruction:
        "先建立信息层级再装饰；留白服务分组；字体保持清晰层级；动效克制并尊重 prefers-reduced-motion；同时检查桌面与窄屏、键盘焦点和加载/错误/空状态。",
      source: "Community methodology summary: taste-skill, impeccable, ui-ux-pro-max ideas",
      license: "Upstream licenses apply; original summary only",
      version: "1.0.0",
      enabled: true,
      priority: 35,
      builtin: true,
      contentHash: "demo-ui",
    },
    {
      id: "builtin-debug",
      name: "排错丹方",
      description: "强制走复现、定位、最小修复、回归验证。",
      triggers: ["报错", "错误", "异常", "崩溃", "bug", "error", "修复"],
      scenarios: ["故障排查", "报错修复"],
      instruction:
        "复现优先于猜测：保留原始错误、步骤、环境和退出码；从调用链定位根因；一次只改一个变量；最小修复后先跑最窄回归。",
      source: "CodeCauldron original",
      license: "MIT",
      version: "1.0.0",
      enabled: true,
      priority: 50,
      builtin: true,
      contentHash: "demo-debug",
    },
    {
      id: "builtin-matt-pocock",
      name: "Matt Pocock 工程丹方",
      description: "用质询、测试驱动和领域建模把模糊需求变成可验证的小步。",
      triggers: ["测试", "类型", "领域", "建模", "拆票", "重构"],
      scenarios: ["测试驱动", "领域建模"],
      instruction:
        "先质询隐藏假设和未定义术语；先写会失败的测试再实现；用领域语言命名；把大工作拆成可独立验收的票据。",
      source: "mattpocock/skills",
      license: "MIT",
      version: "1.0.0",
      enabled: true,
      priority: 20,
      builtin: true,
      contentHash: "demo-matt",
    },
    {
      id: "builtin-superpowers",
      name: "Superpowers 排障丹方",
      description: "系统化脑暴、计划、排错和完成前验证。",
      triggers: ["报错", "错误", "计划", "排错", "验证"],
      scenarios: ["系统排错", "完成前验证"],
      instruction:
        "先明确约束和计划；排错时先复现、读原始错误、提出假设并一次只改一个变量；完成前必须运行验证并核对证据。",
      source: "obra/superpowers",
      license: "MIT",
      version: "1.0.0",
      enabled: true,
      priority: 25,
      builtin: true,
      contentHash: "demo-superpowers",
    },
    {
      id: "builtin-review-qa",
      name: "代码审查与 QA 丹方",
      description: "把安全红线、边界条件和验证证据前置。",
      triggers: ["审查", "review", "qa", "安全", "测试", "验收"],
      scenarios: ["代码审查", "质量保障"],
      instruction:
        "检查空值、空集合、零值、负数、超长输入和并发重入；所有可失败调用必须明确处理；验收必须有命令输出或可复现证据。",
      source: "Methodology summary inspired by gstack and ECC review workflows",
      license: "Upstream licenses apply; original summary only",
      version: "1.0.0",
      enabled: true,
      priority: 40,
      builtin: true,
      contentHash: "demo-review",
    },
    {
      id: "builtin-spec-driven",
      name: "规格驱动丹方",
      description: "大需求先规格、再计划、再任务。",
      triggers: ["大型需求", "从零", "架构", "规格", "计划", "里程碑"],
      scenarios: ["规格驱动", "大型需求"],
      instruction:
        "先写清问题、用户、范围外事项和验收；拆成计划与可独立验证的任务；未验证不得标为完成。",
      source: "github/spec-kit (methodology summary)",
      license: "MIT",
      version: "1.0.0",
      enabled: true,
      priority: 45,
      builtin: true,
      contentHash: "demo-spec",
    },
    {
      id: "builtin-karpathy",
      name: "Karpathy 四原则",
      description: "先想后写、简单优先、外科手术式改动、目标驱动执行。",
      triggers: ["实现", "优化", "重构", "最小改动", "目标"],
      scenarios: ["通用编程", "实现约束"],
      instruction:
        "编码前先想清楚输入、输出、边界与风险；优先最简单可行方案；只做与目标直接相关的外科手术式改动。",
      source: "multica-ai/andrej-karpathy-skills (methodology summary)",
      license: "Upstream license not stated in source brief; independently summarized principles",
      version: "1.0.0",
      enabled: true,
      priority: 30,
      builtin: true,
      contentHash: "demo-karpathy",
    },
  ];
}

export function sectionsFromPrompt(prompt: string): PromptSectionValue[] {
  const defaults: Array<[PromptSectionValue["key"], string]> = [
    ["goal", "目标"],
    ["background", "背景与现状"],
    ["requirements", "具体要求"],
    ["constraints", "约束与边界"],
    ["acceptance", "验收标准"],
    ["workflow", "工作方式"],
  ];
  const parts = prompt.split(/^## \d+\. .+$/m);
  const bodies = parts.slice(1).map((part) => part.trim());
  return defaults.map(([key, title], index) => ({
    key,
    title,
    body: bodies[index] ?? "",
    locked: false,
  }));
}

const seededSections: PromptSectionValue[] = sectionsFromPrompt(`## 1. 目标

在不破坏现有功能的前提下，美化登录页，并交付可验证、可复现的结果。

## 2. 背景与现状

项目栈：React / TypeScript（react ^19.1.0、vite ^7.2.0）。相关文件：\`src/pages/Login/LoginPage.tsx:1-86\`、\`src/pages/Login/login.module.css:1-128\`。

## 3. 具体要求

1. 建立明确的标题、辅助说明、表单和主操作层级。
2. 保留字段名、校验和提交契约。
3. 补齐键盘焦点、错误提示与响应式状态。

## 4. 约束与边界

- 优先只修改登录页及其局部样式。
- 不改认证接口、路由和全局主题；不新增运行时依赖。

## 5. 验收标准

- [ ] 运行 \`pnpm test\`，附退出码和原始输出。
- [ ] 在 1440px 与 390px 验证无横向溢出并附截图。
- [ ] 键盘可完成整个登录流程。

## 6. 工作方式

- 先复述理解并列出关键假设。
- 信息不足时每次只问一个关键问题。
- 改动小而准，完成后逐条给出验证证据。`);

export function createDemoHistory(): GenerationRecord[] {
  return [
    {
      id: "history-demo-1",
      projectId: DEMO_PROJECT.id,
      projectName: DEMO_PROJECT.name,
      originalRequest: "美化登录页",
      promptText: seededSections.map((section, index) => `## ${index + 1}. ${section.title}\n\n${section.body}`).join("\n\n"),
      heat: "standard",
      modelLabel: null,
      usageKind: "offline",
      inputTokens: 0,
      outputTokens: 0,
      latencyMs: 42,
      estimatedCost: null,
      createdAt: "2026-12-29T10:12:00.000Z",
      favorite: true,
      sections: seededSections,
    },
    {
      id: "history-demo-2",
      projectId: DEMO_PROJECT.id,
      projectName: DEMO_PROJECT.name,
      originalRequest: "登录接口偶尔 401，修一下",
      promptText:
        "## 1. 目标\n\n定位并修复登录接口偶发 401，保留现有鉴权契约。\n\n## 2. 背景与现状\n\n相关文件：`src/api/auth.ts:1-64`、`src/session/useSession.ts:1-48`。",
      heat: "deep",
      modelLabel: "qwen2.5-coder:7b",
      usageKind: "model",
      inputTokens: 1820,
      outputTokens: 914,
      latencyMs: 4120,
      estimatedCost: 0,
      createdAt: "2026-12-28T15:22:00.000Z",
      favorite: false,
      sections: sectionsFromPrompt(
        "## 1. 目标\n\n定位并修复登录接口偶发 401，保留现有鉴权契约。\n\n## 2. 背景与现状\n\n相关文件：`src/api/auth.ts:1-64`、`src/session/useSession.ts:1-48`。\n\n## 3. 具体要求\n\n1. 先稳定复现 401。\n\n## 4. 约束与边界\n\n- 不改变公开接口。\n\n## 5. 验收标准\n\n- [ ] 附失败与修复后的请求。\n\n## 6. 工作方式\n\n- 先复现，再定位，一次只改一个变量。",
      ),
    },
    {
      id: "history-demo-3",
      projectId: DEMO_PROJECT.id,
      projectName: DEMO_PROJECT.name,
      originalRequest: "给登录表单补测试",
      promptText:
        "## 1. 目标\n\n为登录表单补关键分支与边界测试。\n\n## 2. 背景与现状\n\n测试框架为 Vitest，现有文件 `src/pages/Login/LoginPage.test.tsx`。",
      heat: "standard",
      modelLabel: null,
      usageKind: "offline",
      inputTokens: 0,
      outputTokens: 0,
      latencyMs: 31,
      estimatedCost: null,
      createdAt: "2026-12-27T09:10:00.000Z",
      favorite: false,
      sections: sectionsFromPrompt(
        "## 1. 目标\n\n为登录表单补关键分支与边界测试。\n\n## 2. 背景与现状\n\n测试框架为 Vitest，现有文件 `src/pages/Login/LoginPage.test.tsx`。\n\n## 3. 具体要求\n\n1. 覆盖校验、提交、失败和加载态。\n\n## 4. 约束与边界\n\n- 不新增测试依赖。\n\n## 5. 验收标准\n\n- [ ] `pnpm test` 通过并附输出。\n\n## 6. 工作方式\n\n- 先失败测试，再实现。",
      ),
    },
  ];
}

export interface MockFile {
  relativePath: string;
  excerpt: string;
  startLine: number;
  endLine: number;
  symbol: string;
  keywords: string[];
}

export const DEMO_FILES: MockFile[] = [
  {
    relativePath: "src/pages/Login/LoginPage.tsx",
    excerpt:
      "export interface LoginForm { email: string; password: string; remember: boolean }\n\nexport function LoginPage() {\n  const [form, setForm] = useState<LoginForm>(initialForm);\n  return <main className=\"login-shell\"><LoginCard form={form} /></main>;\n}",
    startLine: 1,
    endLine: 86,
    symbol: "LoginPage",
    keywords: ["login", "登录", "美化", "页面", "界面", "ui", "style", "form", "表单"],
  },
  {
    relativePath: "src/pages/Login/login.module.css",
    excerpt:
      ".login-shell { display: grid; min-height: 100vh; background: var(--surface-canvas); }\n.login-card { padding: var(--space-6); border-radius: var(--radius-xl); }\n@media (max-width: 640px) { .login-shell { padding: var(--space-4); } }",
    startLine: 1,
    endLine: 128,
    symbol: "login-shell",
    keywords: ["login", "登录", "美化", "样式", "css", "布局", "响应式", "mobile"],
  },
  {
    relativePath: "src/pages/Login/LoginPage.test.tsx",
    excerpt:
      "describe('LoginPage', () => {\n  it('submits valid credentials', async () => { ... });\n  it('announces validation errors', async () => { ... });\n});",
    startLine: 1,
    endLine: 94,
    symbol: "LoginPage",
    keywords: ["login", "登录", "测试", "test", "验证", "验收"],
  },
  {
    relativePath: "AGENTS.md",
    excerpt:
      "Keep changes small. Preserve authentication contracts. Use existing design tokens. Add accessible names and keyboard focus.",
    startLine: 1,
    endLine: 12,
    symbol: "rules",
    keywords: ["规则", "约束", "样式", "页面", "登录", "测试"],
  },
  {
    relativePath: "src/api/auth.ts",
    excerpt:
      "export async function signIn(input: Credentials): Promise<Session> {\n  const response = await client.post('/auth/login', input);\n  return parseSession(response.data);\n}",
    startLine: 12,
    endLine: 64,
    symbol: "signIn",
    keywords: ["login", "登录", "接口", "api", "401", "报错", "错误", "auth", "鉴权", "密码"],
  },
  {
    relativePath: "src/session/useSession.ts",
    excerpt:
      "export function useSession() {\n  const [session, setSession] = useState(loadSession());\n  return { session, refresh: () => refreshSession().then(setSession) };\n}",
    startLine: 9,
    endLine: 48,
    symbol: "useSession",
    keywords: ["session", "登录", "401", "auth", "token", "过期", "状态"],
  },
  {
    relativePath: "src/styles/tokens.css",
    excerpt:
      ":root { --surface-canvas: #f5f1e8; --space-6: 1.5rem; --radius-xl: 1rem; --focus-ring: #166534; }",
    startLine: 1,
    endLine: 42,
    symbol: "tokens",
    keywords: ["样式", "css", "美化", "视觉", "tokens", "页面"],
  },
];

