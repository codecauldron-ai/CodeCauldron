export type Locale = "zh-CN" | "en-US";

export type ViewId =
  | "workbench"
  | "context"
  | "skills"
  | "market"
  | "models"
  | "history"
  | "settings";

export type HeatLevel = "quick" | "standard" | "deep";

export interface TechStack {
  language: string;
  framework: string;
  versions: Record<string, string>;
  packageManager: string;
}

export interface ProjectCommands {
  install: string;
  dev: string;
  build: string;
  test: string;
  lint: string;
}

export interface RuleSummary {
  file: string;
  summary: string;
}

export interface CommitSummary {
  hash: string;
  summary: string;
  time: string;
}

export interface GitStatus {
  branch: string;
  recentCommits: CommitSummary[];
  dirtyFiles: string[];
  diffSummary: string;
}

export interface SymbolRef {
  name: string;
  kind: string;
  file: string;
  line: number;
}

export interface ScanIssue {
  code: string;
  message: string;
  path?: string | null;
}

export interface ScanStats {
  seen: number;
  indexed: number;
  skipped: number;
  bytes: number;
  truncated: boolean;
}

export interface ProjectContextCard {
  projectPath: string;
  techStack: TechStack;
  commands: ProjectCommands;
  rules: RuleSummary[];
  gitStatus: GitStatus;
  directoryDigest: string;
  keyFiles: string[];
  symbols: SymbolRef[];
  indexedAt: string;
  indexVersion: number;
  indexGeneration: number;
  scanId: string;
  scanStats: ScanStats;
  issues: ScanIssue[];
}

export interface RedactionNotice {
  relativePath: string;
  line: number;
  kind: string;
  placeholder: string;
}

export interface ContextSnapshot {
  contextVersionId: string;
  card: ProjectContextCard;
  redactions: RedactionNotice[];
}

export interface ProjectSummary {
  id: string;
  name: string;
  canonicalPath: string;
  pinned: boolean;
  lastOpenedAt: string;
  indexGeneration: number;
  exists: boolean;
}

export interface Citation {
  relativePath: string;
  startLine: number;
  endLine: number;
  symbol?: string | null;
  excerpt: string;
  score: number;
}

export interface PromptSectionValue {
  key: "goal" | "background" | "requirements" | "constraints" | "acceptance" | "workflow";
  title: string;
  body: string;
  locked: boolean;
}

export interface QualityScore {
  goalClarity: number;
  contextSufficiency: number;
  constraintCompleteness: number;
  acceptanceTestability: number;
  total: number;
  missing: string[];
}

export interface UsageSummary {
  kind: "offline" | "model";
  inputTokens: number;
  outputTokens: number;
  estimatedCost?: number | null;
  currency?: string | null;
  latencyMs: number;
}

export interface GenerateRequest {
  originalRequest: string;
  projectPath: string;
  heat: HeatLevel;
  skillIds: string[];
  excludedSkillIds?: string[];
  providerId?: string | null;
  topK: number;
  lockedSections: string[];
  editedSections: Record<string, string>;
}

export interface OrbContext {
  projectName: string | null;
  modelName: string | null;
  locale: "zh-CN" | "en-US";
}

export interface OrbPromptInput {
  request: string;
  heat: HeatLevel;
  autoGenerate: boolean;
}

export interface GenerateResult {
  generationId: string;
  prompt: string;
  sections: PromptSectionValue[];
  score: QualityScore;
  citations: Citation[];
  redactions: RedactionNotice[];
  usage: UsageSummary;
  warnings: string[];
  changeNotes: string[];
}

export interface SkillRecord {
  id: string;
  name: string;
  description: string;
  triggers: string[];
  scenarios: string[];
  instruction: string;
  source: string;
  sourceRevision?: string | null;
  license: string;
  version: string;
  enabled: boolean;
  priority: number;
  builtin: boolean;
  contentHash: string;
}

export type SkillImportStage =
  | "downloading"
  | "validating"
  | "extracting"
  | "importing";

export interface ProviderConfig {
  id: string;
  kind: "openai_compatible" | "anthropic" | "gemini" | "ollama";
  preset?: "openai" | "deepseek" | "custom" | null;
  displayName: string;
  baseUrl: string;
  modelName: string;
  keyringAccount?: string | null;
  enabled: boolean;
  priority: number;
  timeoutMs: number;
  maxRetries: number;
  inputCostPerMillion?: number | null;
  outputCostPerMillion?: number | null;
  currency?: "USD" | "CNY" | null;
  createdAt: string;
  hasKey: boolean;
}

export interface ProviderCapabilities {
  streaming: boolean;
  nonStreamingFallback: boolean;
  requiresKey: boolean;
  customBaseUrl: boolean;
  localOnly: boolean;
  estimatedCost: boolean;
}

export interface GenerationRecord {
  id: string;
  projectId: string;
  projectName: string;
  originalRequest: string;
  promptText: string;
  heat: HeatLevel;
  modelLabel?: string | null;
  usageKind: string;
  inputTokens: number;
  outputTokens: number;
  latencyMs: number;
  estimatedCost?: number | null;
  createdAt: string;
  favorite: boolean;
  sections: PromptSectionValue[];
}

export interface HistoryFilter {
  query: string;
  projectId?: string | null;
  model?: string | null;
  favoriteOnly: boolean;
  heat?: HeatLevel | null;
  from?: string | null;
  to?: string | null;
  limit: number;
  offset: number;
}

export interface UsageBucket {
  bucket: string;
  modelLabel: string;
  requests: number;
  successes: number;
  inputTokens: number;
  outputTokens: number;
  averageDurationMs: number;
  estimatedCost?: number | null;
}

export interface ShortcutMap {
  summon: string;
  quick: string;
  standard: string;
  deep: string;
  copy: string;
  inject: string;
  close: string;
}

export interface AppSettings {
  locale: Locale;
  shortcuts: ShortcutMap;
  topK: number;
  onboardingComplete: boolean;
  agentCommand?: string | null;
}

export interface BootstrapPayload {
  mode: "desktop" | "browser";
  projects: ProjectSummary[];
  activeProject?: ProjectSummary | null;
  context?: ContextSnapshot | null;
  skills: SkillRecord[];
  providers: ProviderConfig[];
  history: GenerationRecord[];
  settings: AppSettings;
  targetTitle?: string | null;
  warnings?: string[];
}

export interface OllamaDetection {
  available: boolean;
  models: string[];
  message: string;
}

export interface RemoteModel {
  id: string;
  displayName: string;
  inputCostPerMillion?: number | null;
  outputCostPerMillion?: number | null;
  currency?: "USD" | "CNY" | null;
}

export interface SpeechResult {
  text: string;
  language?: string | null;
  durationMs: number;
  engine: string;
}

export interface MarketSkill {
  id: string;
  repo: string;
  name: string;
  url: string;
  descriptionEn: string;
  descriptionZh: string;
  stars: number;
  forks: number;
  language?: string | null;
  topics: string[];
  category: string;
  categoryZh: string;
  categoryEn: string;
  access: string;
  license?: string | null;
  updatedAt?: string | null;
  curated: boolean;
}

export interface MarketCategory {
  key: string;
  labelZh: string;
  labelEn: string;
  count: number;
}

export interface MarketPayload {
  items: MarketSkill[];
  fetchedAt: string;
  scanned: number;
  categories: MarketCategory[];
  queries: string[];
  warnings: string[];
  stale: boolean;
  origin: string;
}

export interface ProviderTestResult {
  ok: boolean;
  message: string;
}

export interface InjectionResult {
  outcome: "injected" | "fallback";
  message: string;
}

export interface AgentPreview {
  requestId: string;
  executable: string;
  args: string[];
  cwd: string;
  digest: string;
  display: string;
}

export interface AgentFinished {
  exitCode: number;
  durationMs: number;
  output: string;
  cancelled: boolean;
}

export interface ForegroundProjectDetection {
  projectId?: string | null;
  title?: string | null;
  processName?: string | null;
  reason: string;
}

