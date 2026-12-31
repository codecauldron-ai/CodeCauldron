import { Channel, invoke } from "@tauri-apps/api/core";
import type { CcClient, ExportFile, SaveSkillMetadata } from "./client";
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
  SkillRecord,
  SkillImportStage,
  SpeechResult,
  UsageBucket,
} from "./types";

export class TauriClient implements CcClient {
  readonly mode = "desktop" as const;

  initialize(): Promise<BootstrapPayload> {
    return invoke("initialize_app");
  }

  registerProject(path: string, name?: string): Promise<ProjectSummary> {
    return invoke("register_project", { path, name: name ?? null });
  }

  getContext(projectId: string): Promise<ContextSnapshot | null> {
    return invoke("get_context", { projectId });
  }

  refreshProject(projectId: string): Promise<ContextSnapshot> {
    return invoke("refresh_project", { projectId });
  }

  saveContext(projectId: string, card: ProjectContextCard): Promise<void> {
    return invoke("save_context", { projectId, card });
  }

  removeProject(projectId: string): Promise<void> {
    return invoke("remove_project", { projectId });
  }

  setProjectPinned(projectId: string, pinned: boolean): Promise<void> {
    return invoke("set_project_pinned", { projectId, pinned });
  }

  touchProject(projectId: string): Promise<void> {
    return invoke("touch_project", { projectId });
  }

  detectForegroundProject(): Promise<ForegroundProjectDetection> {
    return invoke("detect_foreground_project");
  }

  generatePrompt(request: GenerateRequest): Promise<GenerateResult> {
    return invoke("generate_prompt", { request });
  }

  setSkillEnabled(skillId: string, enabled: boolean): Promise<void> {
    return invoke("set_skill_enabled", { skillId, enabled });
  }

  deleteSkill(skillId: string): Promise<void> {
    return invoke("delete_skill", { skillId });
  }

  reorderSkills(orderedIds: string[]): Promise<void> {
    return invoke("reorder_skills", { orderedIds });
  }

  saveGenerationAsSkill(
    generationId: string,
    metadata: SaveSkillMetadata,
  ): Promise<string> {
    return invoke("save_generation_as_skill", { generationId, metadata });
  }

  importSkillFolder(path: string): Promise<SkillRecord> {
    return invoke("import_skill_folder", { path });
  }

  importSkillGithub(
    url: string,
    revision?: string,
    prefer?: string,
    onProgress?: (stage: SkillImportStage) => void,
  ): Promise<SkillRecord> {
    const progress = new Channel<SkillImportStage>();
    if (onProgress) progress.onmessage = onProgress;
    return invoke("import_skill_github", {
      url,
      revision: revision ?? null,
      prefer: prefer ?? null,
      progress,
    });
  }

  saveProvider(provider: ProviderConfig, apiKey?: string): Promise<ProviderConfig> {
    return invoke("save_provider", { provider, apiKey: apiKey ?? null });
  }

  deleteProvider(providerId: string): Promise<void> {
    return invoke("delete_provider", { providerId });
  }

  detectOllama(): Promise<OllamaDetection> {
    return invoke("detect_ollama");
  }

  listProviderModels(kind: string, baseUrl: string, apiKey?: string): Promise<RemoteModel[]> {
    return invoke("list_provider_models", { kind, baseUrl, apiKey: apiKey ?? null });
  }

  transcribeAudio(wavBase64: string): Promise<SpeechResult> {
    return invoke("transcribe_audio", { wavBase64 });
  }

  listMarketSkills(refresh: boolean): Promise<MarketPayload> {
    return invoke("list_market_skills", { refresh });
  }

  searchMarketSkills(query: string, refresh: boolean): Promise<MarketPayload> {
    return invoke("search_market_skills", { query, refresh });
  }

  openExternalUrl(url: string): Promise<void> {
    return invoke("open_external_url", { url });
  }

  addSkillTriggers(skillId: string, triggers: string[]): Promise<SkillRecord> {
    return invoke("add_skill_triggers", { skillId, triggers });
  }

  testProvider(providerId: string): Promise<ProviderTestResult> {
    return invoke("test_provider", { providerId });
  }

  searchHistory(filter: HistoryFilter): Promise<GenerationRecord[]> {
    return invoke("search_history", { filter });
  }

  getGeneration(id: string): Promise<GenerationRecord> {
    return invoke("get_generation", { id });
  }

  toggleFavorite(id: string): Promise<boolean> {
    return invoke("toggle_favorite", { id });
  }

  deleteGeneration(id: string): Promise<void> {
    return invoke("delete_generation", { id });
  }

  updateGeneration(
    id: string,
    promptText: string,
    sections: import("./types").PromptSectionValue[],
  ): Promise<void> {
    return invoke("update_generation", { id, promptText, sections });
  }

  exportGeneration(id: string, format: "markdown" | "json"): Promise<ExportFile> {
    return invoke("export_generation", { id, format });
  }

  usageSummary(
    from: string | null,
    to: string | null,
    groupBy: "day" | "model",
  ): Promise<UsageBucket[]> {
    return invoke("usage_summary", { from, to, groupBy });
  }

  getSetting(key: string): Promise<string | null> {
    return invoke("get_setting", { key });
  }

  setSetting(key: string, value: string): Promise<void> {
    return invoke("set_setting", { key, value });
  }

  copyText(text: string): Promise<boolean> {
    return invoke("copy_text", { text });
  }

  injectPrompt(text: string): Promise<InjectionResult> {
    return invoke("inject_prompt", { text });
  }

  previewAgentCommand(prompt: string): Promise<AgentPreview> {
    return invoke("preview_agent_command", { prompt });
  }

  runAgent(requestId: string, digest: string): Promise<AgentFinished> {
    return invoke("run_agent", { requestId, digest });
  }

  cancelAgent(requestId: string): Promise<boolean> {
    return invoke("cancel_agent", { requestId });
  }

  clearAllData(): Promise<void> {
    return invoke("clear_all_data");
  }

  saveSettings(settings: AppSettings): Promise<void> {
    return invoke("save_settings", { settings });
  }

  hideWindow(): Promise<void> {
    return invoke("hide_main_window");
  }

  showOrbWindow(): Promise<void> {
    return invoke("show_orb_window");
  }
}

