import type {
  AgentFinished,
  AgentPreview,
  AppSettings,
  BootstrapPayload,
  ContextSnapshot,
  ForegroundProjectDetection,
  GenerateRequest,
  GenerateResult,
  GenerationRecord,
  HistoryFilter,
  InjectionResult,
  MarketPayload,
  OllamaDetection,
  ProjectContextCard,
  ProjectSummary,
  ProviderConfig,
  ProviderTestResult,
  RemoteModel,
  SkillImportStage,
  SkillRecord,
  SpeechResult,
  UsageBucket,
} from "./types";

export interface ExportFile {
  filename: string;
  content: string;
  savedPath?: string;
  cancelled: boolean;
}

export interface SaveSkillMetadata {
  name: string;
  description: string;
  triggers: string[];
  scenarios: string[];
}

export interface CcClient {
  readonly mode: "desktop" | "browser";
  initialize(): Promise<BootstrapPayload>;
  registerProject(path: string, name?: string): Promise<ProjectSummary>;
  getContext(projectId: string): Promise<ContextSnapshot | null>;
  refreshProject(projectId: string): Promise<ContextSnapshot>;
  saveContext(projectId: string, card: ProjectContextCard): Promise<void>;
  removeProject(projectId: string): Promise<void>;
  setProjectPinned(projectId: string, pinned: boolean): Promise<void>;
  touchProject(projectId: string): Promise<void>;
  detectForegroundProject(): Promise<ForegroundProjectDetection>;
  generatePrompt(request: GenerateRequest): Promise<GenerateResult>;
  setSkillEnabled(skillId: string, enabled: boolean): Promise<void>;
  deleteSkill(skillId: string): Promise<void>;
  reorderSkills(orderedIds: string[]): Promise<void>;
  saveGenerationAsSkill(generationId: string, metadata: SaveSkillMetadata): Promise<string>;
  importSkillFolder(path: string): Promise<SkillRecord>;
  importSkillGithub(
    url: string,
    revision?: string,
    prefer?: string,
    onProgress?: (stage: SkillImportStage) => void,
  ): Promise<SkillRecord>;
  saveProvider(provider: ProviderConfig, apiKey?: string): Promise<ProviderConfig>;
  deleteProvider(providerId: string): Promise<void>;
  detectOllama(): Promise<OllamaDetection>;
  listProviderModels(kind: string, baseUrl: string, apiKey?: string): Promise<RemoteModel[]>;
  transcribeAudio(wavBase64: string): Promise<SpeechResult>;
  listMarketSkills(refresh: boolean): Promise<MarketPayload>;
  searchMarketSkills(query: string, refresh: boolean): Promise<MarketPayload>;
  openExternalUrl(url: string): Promise<void>;
  addSkillTriggers(skillId: string, triggers: string[]): Promise<SkillRecord>;
  testProvider(providerId: string): Promise<ProviderTestResult>;
  searchHistory(filter: HistoryFilter): Promise<GenerationRecord[]>;
  getGeneration(id: string): Promise<GenerationRecord>;
  toggleFavorite(id: string): Promise<boolean>;
  deleteGeneration(id: string): Promise<void>;
  updateGeneration(
    id: string,
    promptText: string,
    sections: import("./types").PromptSectionValue[],
  ): Promise<void>;
  exportGeneration(id: string, format: "markdown" | "json"): Promise<ExportFile>;
  usageSummary(
    from: string | null,
    to: string | null,
    groupBy: "day" | "model",
  ): Promise<UsageBucket[]>;
  getSetting(key: string): Promise<string | null>;
  setSetting(key: string, value: string): Promise<void>;
  copyText(text: string): Promise<boolean>;
  injectPrompt(text: string): Promise<InjectionResult>;
  previewAgentCommand(prompt: string): Promise<AgentPreview>;
  runAgent(requestId: string, digest: string): Promise<AgentFinished>;
  cancelAgent(requestId: string): Promise<boolean>;
  clearAllData(): Promise<void>;
  saveSettings(settings: AppSettings): Promise<void>;
  hideWindow(): Promise<void>;
  showOrbWindow(): Promise<void>;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

