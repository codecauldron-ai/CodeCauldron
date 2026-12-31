import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AlertCircle, CheckCircle2, FolderOpen, Info, X } from "lucide-react";
import { Sidebar } from "./components/Sidebar";
import { Topbar } from "./components/Topbar";
import { PromptOrb } from "./components/PromptOrb";
import { ContextView } from "./features/context/ContextView";
import { HistoryView } from "./features/history/HistoryView";
import { ModelsView } from "./features/models/ModelsView";
import { Onboarding } from "./features/onboarding/Onboarding";
import { AgentModal } from "./features/publish/AgentModal";
import { ProjectModal } from "./features/projects/ProjectModal";
import { SettingsView } from "./features/settings/SettingsView";
import { SkillsView } from "./features/skills/SkillsView";
import { Workbench } from "./features/workbench/Workbench";
import { SkillMarketView } from "./features/market/SkillMarketView";
import {
  autoMatchedSkills,
  intentSearchQuery,
  intentTriggers,
  suggestMarketItems,
} from "./lib/skill-intent";
import { I18nProvider, useI18n } from "./i18n";
import { getCcClient } from "./lib/get-client";
import type { SaveSkillMetadata } from "./lib/client";
import { matchesShortcut } from "./lib/shortcuts";
import {
  fillDeterministic,
  recomputeScore,
  renderPrompt,
} from "./lib/prompt-utils";
import type {
  AgentFinished,
  AgentPreview,
  AppSettings,
  BootstrapPayload,
  ContextSnapshot,
  ForegroundProjectDetection,
  GenerateResult,
  GenerationRecord,
  HeatLevel,
  HistoryFilter,
  Locale,
  MarketSkill,
  ProjectContextCard,
  ProjectSummary,
  PromptSectionValue,
  ProviderConfig,
  OrbPromptInput,
  SkillImportStage,
  SkillRecord,
  UsageBucket,
  ViewId,
} from "./lib/types";

const client = getCcClient();
const SCANNER_INDEX_VERSION = 2;
const PINNED_RECIPES_STORAGE_KEY = ["cc", "workbench", "recipes", "v2"].join(".");

export default function App() {
  const [bootstrap, setBootstrap] = useState<BootstrapPayload | null>(null);
  const [fatalError, setFatalError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void client
      .initialize()
      .then((payload) => {
        if (active) setBootstrap(payload);
      })
      .catch((error: unknown) => {
        if (active) setFatalError(errorMessage(error));
      });
    return () => {
      active = false;
    };
  }, []);

  if (fatalError) {
    return (
      <div className="fatal-screen">
        <AlertCircle size={28} />
        <h1>CodeCauldron could not start</h1>
        <p>{fatalError}</p>
        <button type="button" className="primary-button" onClick={() => window.location.reload()}>
          Retry
        </button>
      </div>
    );
  }

  if (!bootstrap) {
    return (
      <div className="boot-screen">
        <div className="brand-mark large">
          <span>&lt;/&gt;</span>
        </div>
        <div className="boot-line" />
        <p>CodeCauldron</p>
      </div>
    );
  }

  return (
    <I18nProvider initialLocale={bootstrap.settings.locale}>
      <AppShell initial={bootstrap} />
    </I18nProvider>
  );
}

function AppShell({ initial }: { initial: BootstrapPayload }) {
  const { t, locale, setLocale } = useI18n();
  const [view, setView] = useState<ViewId>("workbench");
  const [projects, setProjects] = useState<ProjectSummary[]>(initial.projects);
  const [activeProject, setActiveProject] = useState<ProjectSummary | null>(
    initial.activeProject ?? null,
  );
  const [context, setContext] = useState<ContextSnapshot | null>(
    initial.context ?? null,
  );
  const [skills, setSkills] = useState<SkillRecord[]>(initial.skills);
  const [providers, setProviders] = useState<ProviderConfig[]>(initial.providers);
  const [history, setHistory] = useState<GenerationRecord[]>(initial.history);
  const [settings, setSettings] = useState<AppSettings>(initial.settings);
  const [targetTitle, setTargetTitle] = useState<string | null>(
    initial.targetTitle ?? null,
  );
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [showOnboarding, setShowOnboarding] = useState(
    !initial.settings.onboardingComplete,
  );
  const [browserOrbOpen, setBrowserOrbOpen] = useState(false);
  const [original, setOriginal] = useState("");
  const [heat, setHeat] = useState<HeatLevel>("standard");
  const [selectedSkillIds, setSelectedSkillIds] = useState<string[]>(
    () => loadRecipePreferences().pinned,
  );
  const [excludedSkillIds, setExcludedSkillIds] = useState<string[]>(
    () => loadRecipePreferences().excluded,
  );
  const [skillSuggestion, setSkillSuggestion] = useState<{
    requestText: string;
    query: string;
    loading: boolean;
    items: MarketSkill[];
  } | null>(null);
  const [installingSuggestion, setInstallingSuggestion] = useState(false);
  const [result, setResult] = useState<GenerateResult | null>(null);
  const [sections, setSections] = useState<PromptSectionValue[]>([]);
  const [streamingText, setStreamingText] = useState("");
  const [streamingPhase, setStreamingPhase] = useState("standard");
  const [agentOutput, setAgentOutput] = useState("");
  const [draggingFolder, setDraggingFolder] = useState(false);
  const [historyDepth, setHistoryDepth] = useState({ undo: 0, redo: 0 });
  const [favorite, setFavorite] = useState(false);
  const [generating, setGenerating] = useState(false);
  const [filling, setFilling] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [projectModalOpen, setProjectModalOpen] = useState(false);
  const [agentState, setAgentState] = useState<{
    preview: AgentPreview | null;
    error: string | null;
    running: boolean;
    cancelling: boolean;
    finished: AgentFinished | null;
  } | null>(null);
  const [toast, setToast] = useState<{
    id: number;
    message: string;
    tone: "neutral" | "success" | "warning" | "error";
  } | null>(null);
  const showcaseStarted = useRef(false);
  const undoStack = useRef<PromptSectionValue[][]>([]);
  const redoStack = useRef<PromptSectionValue[][]>([]);
  const activeAgentRequest = useRef<string | null>(null);
  const activeProjectIdRef = useRef<string | null>(activeProject?.id ?? null);
  const refreshTaskRef = useRef<{
    projectId: string;
    promise: Promise<boolean>;
  } | null>(null);
  activeProjectIdRef.current = activeProject?.id ?? null;

  const showToast = useCallback(
    (message: string, tone: "neutral" | "success" | "warning" | "error" = "neutral") => {
      setToast({ id: Date.now(), message, tone });
    },
    [],
  );

  useEffect(() => {
    if (!toast) return;
    const handle = window.setTimeout(() => setToast(null), 3600);
    return () => window.clearTimeout(handle);
  }, [toast]);

  useEffect(() => {
    try {
      window.localStorage.setItem(
        PINNED_RECIPES_STORAGE_KEY,
        JSON.stringify({
          pinned: selectedSkillIds,
          excluded: excludedSkillIds,
        }),
      );
    } catch {
    }
  }, [excludedSkillIds, selectedSkillIds]);

  useEffect(() => {
    if (!initial.warnings?.length) return;
    showToast(initial.warnings.join(" | "), "warning");
  }, [initial.warnings, showToast]);

  const syncHistoryDepth = useCallback(() => {
    setHistoryDepth({
      undo: undoStack.current.length,
      redo: redoStack.current.length,
    });
  }, []);

  const resetHistory = useCallback(() => {
    undoStack.current = [];
    redoStack.current = [];
    syncHistoryDepth();
  }, [syncHistoryDepth]);

  const pushUndo = useCallback(
    (snapshot: PromptSectionValue[]) => {
      undoStack.current.push(snapshot.map((section) => ({ ...section })));
      if (undoStack.current.length > 50) undoStack.current.shift();
      redoStack.current = [];
      syncHistoryDepth();
    },
    [syncHistoryDepth],
  );

  const applySections = useCallback(
    (next: PromptSectionValue[]) => {
      setSections(next);
      setResult((previous) =>
        previous
          ? {
              ...previous,
              sections: next,
              prompt: renderPrompt(next),
              score: recomputeScore(next, previous.citations, heat),
            }
          : previous,
      );
    },
    [heat],
  );

  const handleUndo = useCallback(() => {
    const previous = undoStack.current.pop();
    if (!previous) return;
    redoStack.current.push(sections.map((section) => ({ ...section })));
    applySections(previous);
    syncHistoryDepth();
  }, [applySections, sections, syncHistoryDepth]);

  const handleRedo = useCallback(() => {
    const next = redoStack.current.pop();
    if (!next) return;
    undoStack.current.push(sections.map((section) => ({ ...section })));
    applySections(next);
    syncHistoryDepth();
  }, [applySections, sections, syncHistoryDepth]);

  const handleGlossaryReplacement = useCallback(
    (next: PromptSectionValue[]): boolean => {
      if (JSON.stringify(next) === JSON.stringify(sections)) return false;
      pushUndo(sections);
      applySections(next);
      return true;
    },
    [applySections, pushUndo, sections],
  );

  const reloadHistory = useCallback(async () => {
    const rows = await client.searchHistory({
      query: "",
      favoriteOnly: false,
      limit: 50,
      offset: 0,
    });
    setHistory(rows);
  }, []);

  useEffect(() => {
    const generationId = result?.generationId;
    if (!generationId || sections.length !== 6) return;
    const handle = window.setTimeout(() => {
      const promptText = renderPrompt(sections);
      void client
        .updateGeneration(generationId, promptText, sections)
        .then(() => {
          setHistory((current) =>
            current.map((record) =>
              record.id === generationId
                ? { ...record, promptText, sections }
                : record,
            ),
          );
        })
        .catch((error: unknown) => {
          showToast(t("toast.failed", { message: errorMessage(error) }), "error");
        });
    }, 500);
    return () => window.clearTimeout(handle);
  }, [result?.generationId, sections, showToast, t]);

  const runGenerate = useCallback(
    async (
      requestText: string,
      requestedHeat: HeatLevel = heat,
      options: { quiet?: boolean } = {},
    ): Promise<boolean> => {
      if (!activeProject) {
        showToast(t("error.noProject"), "error");
        return false;
      }
      if (!requestText.trim()) {
        showToast(t("error.emptyRequest"), "error");
        return false;
      }
      setGenerating(true);
      setOriginal(requestText);
      setStreamingText("");
      setStreamingPhase(requestedHeat);
      try {
        const locked = sections.filter((section) => section.locked);
        const lockedSections = locked.map((section) => section.key);
        const editedSections = Object.fromEntries(
          locked.map((section) => [section.key, section.body]),
        );
        const generated = await client.generatePrompt({
          originalRequest: requestText.trim(),
          projectPath: activeProject.canonicalPath,
          heat: requestedHeat,
          skillIds: selectedSkillIds,
          excludedSkillIds,
          providerId: providers.find((provider) => provider.enabled)?.id ?? null,
          topK: settings.topK,
          lockedSections,
          editedSections,
        });
        setResult(generated);
        setSections(generated.sections);
        resetHistory();
        setFavorite(false);
        const excluded = new Set(
          excludedSkillIds.filter((skillId) => !selectedSkillIds.includes(skillId)),
        );
        const enabledSkills = skills.filter(
          (skill) => skill.enabled && !excluded.has(skill.id),
        );
        if (autoMatchedSkills(requestText, enabledSkills).length > 0) {
          setSkillSuggestion(null);
        } else {
          const query = intentSearchQuery(requestText);
          if (!query) {
            setSkillSuggestion(null);
          } else {
            const normalized = requestText.trim();
            setSkillSuggestion({ requestText: normalized, query, loading: true, items: [] });
            void client
              .listMarketSkills(false)
              .then((payload) => {
                setSkillSuggestion((current) => {
                  if (!current || current.requestText !== normalized) return current;
                  return {
                    ...current,
                    loading: false,
                    items: suggestMarketItems(payload.items, normalized),
                  };
                });
              })
              .catch(() => {
                setSkillSuggestion((current) =>
                  current && current.requestText === normalized ? null : current,
                );
              });
          }
        }
        await reloadHistory();
        if (!options.quiet) showToast(t("toast.generated"), "success");
        return true;
      } catch (error) {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
        return false;
      } finally {
        setStreamingText("");
        setGenerating(false);
      }
    },
    [
      activeProject,
      excludedSkillIds,
      heat,
      providers,
      reloadHistory,
      resetHistory,
      sections,
      selectedSkillIds,
      skills,
      settings.topK,
      showToast,
      t,
    ],
  );

  useEffect(() => {
    if (showcaseStarted.current) return;
    if (
      initial.mode === "browser" &&
      initial.settings.onboardingComplete &&
      initial.context &&
      initial.activeProject
    ) {
      showcaseStarted.current = true;
      setOriginal("美化登录页");
      void runGenerate("美化登录页", "standard", { quiet: true });
    }
  }, [initial, runGenerate]);

  useEffect(() => {
    if (client.mode !== "desktop") return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listen<{ request: string; heat: HeatLevel; autoGenerate: boolean }>(
      "orb://request",
      (event) => {
        if (disposed) return;
        const { request, heat: requestedHeat, autoGenerate } = event.payload;
        setShowOnboarding(false);
        setView("workbench");
        setOriginal(request);
        setHeat(requestedHeat);
        if (autoGenerate) {
          void runGenerate(request, requestedHeat);
        } else {
          showToast(t("orb.brought"), "success");
          window.setTimeout(() => document.getElementById("request-input")?.focus(), 80);
        }
      },
    ).then((dispose) => {
      if (disposed) dispose();
      else unlisten = dispose;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [runGenerate, showToast, t]);

  const doCopy = useCallback(async () => {
    if (!result) return;
    const copied = await client.copyText(result.prompt);
    showToast(
      copied ? t("toast.copied") : t("toast.copyFailed"),
      copied ? "success" : "warning",
    );
  }, [result, showToast, t]);

  const doInject = useCallback(async () => {
    if (!result) return;
    try {
      const injection = await client.injectPrompt(result.prompt);
      if (injection.outcome === "injected") {
        showToast(t("toast.injectSuccess"), "success");
      } else {
        await client.copyText(result.prompt);
        showToast(t("toast.injectFallback"), "warning");
      }
    } catch (error) {
      await client.copyText(result.prompt);
      showToast(
        `${t("toast.injectFallback")} (${errorMessage(error)})`,
        "warning",
      );
    }
  }, [result, showToast, t]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      const target = event.target;
      const inSectionEditor =
        target instanceof HTMLTextAreaElement && target.classList.contains("section-editor");
      if (
        inSectionEditor &&
        (event.ctrlKey || event.metaKey) &&
        !event.altKey &&
        event.key.toLowerCase() === "z"
      ) {
        event.preventDefault();
        if (event.shiftKey) handleRedo();
        else handleUndo();
        return;
      }
      if (
        inSectionEditor &&
        (event.ctrlKey || event.metaKey) &&
        !event.altKey &&
        event.key.toLowerCase() === "y"
      ) {
        event.preventDefault();
        handleRedo();
        return;
      }
      if (matchesShortcut(event, settings.shortcuts.close)) {
        event.preventDefault();
        if (agentState) {
          if (!agentState.running) {
            activeAgentRequest.current = null;
            setAgentState(null);
          }
        } else if (projectModalOpen) {
          setProjectModalOpen(false);
        } else if (client.mode === "desktop") {
          void client.hideWindow();
        }
        return;
      }
      if (matchesShortcut(event, settings.shortcuts.quick)) {
        event.preventDefault();
        setHeat("quick");
      } else if (matchesShortcut(event, settings.shortcuts.standard)) {
        event.preventDefault();
        setHeat("standard");
      } else if (matchesShortcut(event, settings.shortcuts.deep)) {
        event.preventDefault();
        setHeat("deep");
      } else if (matchesShortcut(event, settings.shortcuts.copy)) {
        event.preventDefault();
        void doCopy();
      } else if (matchesShortcut(event, settings.shortcuts.inject)) {
        event.preventDefault();
        void doInject();
      } else if (matchesShortcut(event, settings.shortcuts.summon)) {
        event.preventDefault();
        setShowOnboarding(false);
        setView("workbench");
        window.setTimeout(() => document.getElementById("request-input")?.focus(), 60);
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [
    agentState,
    doCopy,
    doInject,
    handleRedo,
    handleUndo,
    projectModalOpen,
    settings.shortcuts,
  ]);

  useEffect(() => {
    if (client.mode !== "desktop") return;
    let disposed = false;
    let unlisten: Array<() => void> = [];
    const register = async () => {
      const registered = await Promise.all([
        listen("shortcut://triggered", () => {
          setShowOnboarding(false);
          setView("workbench");
          window.setTimeout(() => document.getElementById("request-input")?.focus(), 60);
        }),
        listen<string | null>("target://changed", (event) => {
          setTargetTitle(event.payload ?? null);
        }),
        listen<{ phase: string; delta: string; reset: boolean }>(
          "prompt://delta",
          (event) => {
            if (event.payload.reset) {
              setStreamingPhase(event.payload.phase);
              setStreamingText(event.payload.delta);
            } else {
              setStreamingText((current) => current + event.payload.delta);
            }
          },
        ),
        listen<{ requestId: string; stream: string; text: string }>(
          "agent://output",
          (event) => {
            if (activeAgentRequest.current === event.payload.requestId) {
              setAgentOutput((current) => current + event.payload.text);
            }
          },
        ),
      ]);
      if (disposed) registered.forEach((fn) => fn());
      else unlisten = registered;
    };
    void register();
    return () => {
      disposed = true;
      unlisten.forEach((fn) => fn());
    };
  }, []);

  const handleSectionChange = useCallback(
    (key: PromptSectionValue["key"], body: string) => {
      const currentSection = sections.find((section) => section.key === key);
      if (!currentSection || currentSection.body === body) return;
      pushUndo(sections);
      applySections(
        sections.map((section) =>
          section.key === key ? { ...section, body } : section,
        ),
      );
    },
    [applySections, pushUndo, sections],
  );

  const handleToggleLock = useCallback(
    (key: PromptSectionValue["key"]) => {
      pushUndo(sections);
      applySections(
        sections.map((section) =>
          section.key === key ? { ...section, locked: !section.locked } : section,
        ),
      );
    },
    [applySections, pushUndo, sections],
  );

  const handleFill = useCallback(async () => {
    if (!result) return;
    setFilling(true);
    await new Promise((resolve) => window.setTimeout(resolve, 180));
    const filled = fillDeterministic(
      sections,
      context?.card ?? null,
      result.citations,
      locale,
    );
    const score = recomputeScore(filled.sections, result.citations, heat);
    const updated: GenerateResult = {
      ...result,
      sections: filled.sections,
      prompt: renderPrompt(filled.sections),
      score,
      changeNotes: [...new Set([...result.changeNotes, ...filled.notes])],
      warnings: result.warnings.filter((warning) => !/Quick mode|一转模式/.test(warning)),
    };
    if (JSON.stringify(filled.sections) !== JSON.stringify(sections)) {
      pushUndo(sections);
    }
    setSections(filled.sections);
    setResult(updated);
    setFilling(false);
    showToast(t("toast.filled"), "success");
  }, [context, heat, locale, pushUndo, result, sections, showToast, t]);

  const handleFavorite = useCallback(async () => {
    if (!result) return;
    try {
      const next = await client.toggleFavorite(result.generationId);
      setFavorite(next);
      setHistory((current) =>
        current.map((record) =>
          record.id === result.generationId ? { ...record, favorite: next } : record,
        ),
      );
      showToast(t("toast.saved"), "success");
    } catch (error) {
      showToast(t("toast.failed", { message: errorMessage(error) }), "error");
    }
  }, [result, showToast, t]);

  const registerAndScan = useCallback(
    async (path: string, name?: string): Promise<ProjectSummary> => {
      const registered = await client.registerProject(path, name);
      const snapshot = await client.refreshProject(registered.id);
      const project: ProjectSummary = {
        ...registered,
        indexGeneration: snapshot.card.indexGeneration,
        lastOpenedAt: new Date().toISOString(),
      };
      setProjects((current) => {
        const rest = current.filter((item) => item.id !== project.id);
        return sortProjects([project, ...rest]).slice(0, 10);
      });
      setActiveProject(project);
      setContext(snapshot);
      setResult(null);
      setSections([]);
      resetHistory();
      setFavorite(false);
      return project;
    },
    [resetHistory],
  );

  const selectProject = useCallback(
    async (project: ProjectSummary) => {
      try {
        await client.touchProject(project.id);
        const snapshot =
          (await client.getContext(project.id)) ?? (await client.refreshProject(project.id));
        const updated = {
          ...project,
          lastOpenedAt: new Date().toISOString(),
          indexGeneration: snapshot.card.indexGeneration,
        };
        setProjects((current) =>
          sortProjects(
            current.map((item) => (item.id === project.id ? updated : item)),
          ),
        );
        setActiveProject(updated);
        setContext(snapshot);
        setResult(null);
        setSections([]);
        resetHistory();
        setFavorite(false);
      } catch (error) {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
      }
    },
    [resetHistory, showToast, t],
  );

  const handleRegisterProject = useCallback(
    async (path: string) => {
      await registerAndScan(path);
      showToast(t("toast.refreshed"), "success");
    },
    [registerAndScan, showToast, t],
  );

  useEffect(() => {
    if (client.mode !== "desktop") return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "enter") {
          setDraggingFolder(true);
        } else if (event.payload.type === "leave") {
          setDraggingFolder(false);
        } else if (event.payload.type === "drop") {
          setDraggingFolder(false);
          const path = event.payload.paths[0];
          if (!path) return;
          void registerAndScan(path)
            .then(() => {
              setShowOnboarding(false);
              setView("workbench");
              showToast(t("toast.refreshed"), "success");
            })
            .catch((error: unknown) => {
              showToast(t("toast.failed", { message: errorMessage(error) }), "error");
            });
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((error: unknown) => {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [registerAndScan, showToast, t]);

  const handleUseDemo = useCallback(async () => {
    await registerAndScan("D:\\work\\shop-web", "shop-web");
  }, [registerAndScan]);

  const handlePin = useCallback(
    async (project: ProjectSummary, pinned: boolean) => {
      try {
        await client.setProjectPinned(project.id, pinned);
        setProjects((current) =>
          sortProjects(
            current.map((item) => (item.id === project.id ? { ...item, pinned } : item)),
          ),
        );
        if (activeProject?.id === project.id) {
          setActiveProject({ ...activeProject, pinned });
        }
      } catch (error) {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
      }
    },
    [activeProject, showToast, t],
  );

  const handleRemoveProject = useCallback(
    async (project: ProjectSummary) => {
      try {
        await client.removeProject(project.id);
        const remaining = projects.filter((item) => item.id !== project.id);
        setProjects(remaining);
        if (activeProject?.id === project.id) {
          span_next_active(remaining, setActiveProject, setContext, setResult, setSections, client);
          resetHistory();
        }
        showToast(t("toast.deleted"), "neutral");
      } catch (error) {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
      }
    },
    [activeProject, projects, resetHistory, showToast, t],
  );

  const handleDetect = useCallback(async (): Promise<ForegroundProjectDetection> => {
    return client.detectForegroundProject();
  }, []);

  const handleRefreshContext = useCallback(
    async (silent = false): Promise<boolean> => {
      const project = activeProject;
      if (!project) return false;
      const currentTask = refreshTaskRef.current;
      if (currentTask?.projectId === project.id) return currentTask.promise;

      const task = {
        projectId: project.id,
        promise: Promise.resolve(false),
      };
      const run = (async () => {
        setRefreshing(true);
        try {
          const snapshot = await client.refreshProject(project.id);
          if (activeProjectIdRef.current !== project.id) return false;
          setContext(snapshot);
          const updated = {
            ...project,
            indexGeneration: snapshot.card.indexGeneration,
            lastOpenedAt: new Date().toISOString(),
          };
          setActiveProject(updated);
          setProjects((current) =>
            sortProjects(
              current.map((item) => (item.id === updated.id ? updated : item)),
            ),
          );
          if (!silent) showToast(t("toast.refreshed"), "success");
          return true;
        } catch (error) {
          if (activeProjectIdRef.current === project.id) {
            showToast(t("toast.failed", { message: errorMessage(error) }), "error");
          }
          return false;
        } finally {
          if (refreshTaskRef.current === task) {
            refreshTaskRef.current = null;
            setRefreshing(false);
          }
        }
      })();
      task.promise = run;
      refreshTaskRef.current = task;
      return run;
    },
    [activeProject, showToast, t],
  );

  const autoRefreshedProjects = useRef<Set<string>>(new Set());
  useEffect(() => {
    if (!activeProject || !context) return;
    if ((context.card.indexVersion ?? 1) >= SCANNER_INDEX_VERSION) return;
    if (autoRefreshedProjects.current.has(activeProject.id)) return;
    const projectId = activeProject.id;
    autoRefreshedProjects.current.add(projectId);
    void handleRefreshContext(true).then((ok) => {
      if (!ok) autoRefreshedProjects.current.delete(projectId);
    });
  }, [activeProject, context, handleRefreshContext]);

  const handleSaveContext = useCallback(
    async (card: ProjectContextCard) => {
      if (!activeProject || !context) return;
      try {
        await client.saveContext(activeProject.id, card);
        setContext({ ...context, card });
        showToast(t("toast.saved"), "success");
      } catch (error) {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
        throw error;
      }
    },
    [activeProject, context, showToast, t],
  );

  const handleSkillToggle = useCallback(
    async (skillId: string, enabled: boolean) => {
      try {
        await client.setSkillEnabled(skillId, enabled);
        setSkills((current) =>
          current.map((skill) => (skill.id === skillId ? { ...skill, enabled } : skill)),
        );
      } catch (error) {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
      }
    },
    [showToast, t],
  );

  const handleSkillImport = useCallback(
    async (
      kind: "folder" | "github",
      value: string,
      revision?: string,
      onProgress?: (stage: SkillImportStage) => void,
    ): Promise<SkillRecord> => {
      const imported =
        kind === "folder"
          ? await client.importSkillFolder(value)
          : await client.importSkillGithub(value, revision, undefined, onProgress);
      setSkills((current) => {
        const rest = current.filter((skill) => skill.id !== imported.id);
        return [...rest, imported].sort(
          (left, right) => left.priority - right.priority || left.id.localeCompare(right.id),
        );
      });
      showToast(t("toast.saved"), "success");
      return imported;
    },
    [showToast, t],
  );

  const handleSkillDelete = useCallback(
    async (skillId: string) => {
      try {
        await client.deleteSkill(skillId);
        setSkills((current) => current.filter((skill) => skill.id !== skillId));
        setSelectedSkillIds((current) => current.filter((id) => id !== skillId));
        showToast(t("toast.deleted"), "success");
      } catch (error) {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
      }
    },
    [showToast, t],
  );

  const handleSkillMove = useCallback(
    async (skillId: string, direction: -1 | 1) => {
      const index = skills.findIndex((skill) => skill.id === skillId);
      const target = index + direction;
      if (index < 0 || target < 0 || target >= skills.length) return;
      const reordered = [...skills];
      [reordered[index], reordered[target]] = [reordered[target], reordered[index]];
      const normalized = reordered.map((skill, position) => ({
        ...skill,
        priority: (position + 1) * 10,
      }));
      setSkills(normalized);
      try {
        await client.reorderSkills(normalized.map((skill) => skill.id));
      } catch (error) {
        setSkills(skills);
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
      }
    },
    [showToast, skills, t],
  );

  const handleSaveProvider = useCallback(
    async (provider: ProviderConfig, apiKey?: string): Promise<ProviderConfig> => {
      const saved = await client.saveProvider(provider, apiKey);
      setProviders((current) => {
        const rest = current.filter((item) => item.id !== saved.id);
        return [...rest, saved].sort(
          (left, right) => left.priority - right.priority || left.createdAt.localeCompare(right.createdAt),
        );
      });
      showToast(t("toast.saved"), "success");
      return saved;
    },
    [showToast, t],
  );

  const handleDeleteProvider = useCallback(
    async (providerId: string) => {
      await client.deleteProvider(providerId);
      setProviders((current) => current.filter((item) => item.id !== providerId));
      showToast(t("toast.deleted"), "success");
    },
    [showToast, t],
  );

  const handleDetectOllama = useCallback(async () => client.detectOllama(), []);
  const handleListProviderModels = useCallback(
    (kind: string, baseUrl: string, apiKey?: string) =>
      client.listProviderModels(kind, baseUrl, apiKey),
    [],
  );
  const handleTranscribeAudio = useCallback(
    (wavBase64: string) => client.transcribeAudio(wavBase64),
    [],
  );
  const handleOriginalChange = useCallback((value: string) => {
    setOriginal(value);
    setSkillSuggestion((current) =>
      current && current.requestText !== value.trim() ? null : current,
    );
  }, []);
  const handleInstallSuggestion = useCallback(
    async (item: MarketSkill) => {
      if (!skillSuggestion) return;
      setInstallingSuggestion(true);
      try {
        const triggers = intentTriggers(skillSuggestion.requestText);
        const prefer = `${skillSuggestion.query} ${triggers.join(" ")}`.trim();
        let imported = await client.importSkillGithub(item.url, undefined, prefer);
        if (triggers.length > 0) {
          imported = await client.addSkillTriggers(imported.id, triggers);
        }
        setSkills((current) => {
          const rest = current.filter((skill) => skill.id !== imported.id);
          return [...rest, imported].sort(
            (left, right) => left.priority - right.priority || left.id.localeCompare(right.id),
          );
        });
        setSkillSuggestion(null);
        showToast(t("suggest.installed", { name: imported.name }), "success");
      } catch (error) {
        showToast(t("suggest.installFailed", { message: errorMessage(error) }), "error");
      } finally {
        setInstallingSuggestion(false);
      }
    },
    [skillSuggestion, showToast, t],
  );
  const handleListMarketSkills = useCallback(
    (refresh: boolean) => client.listMarketSkills(refresh),
    [],
  );
  const handleSearchMarketSkills = useCallback(
    (query: string, refresh: boolean) => client.searchMarketSkills(query, refresh),
    [],
  );
  const handleOpenMarketUrl = useCallback(
    async (url: string) => {
      if (client.mode === "desktop") {
        await client.openExternalUrl(url);
      } else {
        window.open(url, "_blank", "noopener,noreferrer");
      }
    },
    [],
  );
  const handleTestProvider = useCallback(
    async (providerId: string) => client.testProvider(providerId),
    [],
  );
  const handleUseOllama = useCallback(
    async (model: string) => {
      await handleSaveProvider(
        {
          id: `provider-${Date.now()}`,
          kind: "ollama",
          preset: null,
          displayName: "Ollama",
          baseUrl: "http://127.0.0.1:11434",
          modelName: model,
          keyringAccount: null,
          enabled: true,
          priority: providers.length * 10 + 10,
          timeoutMs: 60_000,
          maxRetries: 1,
          inputCostPerMillion: null,
          outputCostPerMillion: null,
          currency: null,
          createdAt: "",
          hasKey: false,
        },
        undefined,
      );
    },
    [handleSaveProvider, providers.length],
  );
  const loadUsage = useCallback(
    (groupBy: "day" | "model"): Promise<UsageBucket[]> =>
      client.usageSummary(null, null, groupBy),
    [],
  );

  const handleSearchHistory = useCallback(
    (filter: HistoryFilter) => client.searchHistory(filter),
    [],
  );
  const handleToggleHistoryFavorite = useCallback(
    async (id: string) => {
      const next = await client.toggleFavorite(id);
      setHistory((current) =>
        current.map((record) => (record.id === id ? { ...record, favorite: next } : record)),
      );
      if (result?.generationId === id) setFavorite(next);
      return next;
    },
    [result],
  );
  const handleDeleteHistory = useCallback(async (id: string) => {
    await client.deleteGeneration(id);
    setHistory((current) => current.filter((record) => record.id !== id));
  }, []);
  const handleExportHistory = useCallback(
    async (record: GenerationRecord, format: "markdown" | "json") => {
      try {
        const file = await client.exportGeneration(record.id, format);
        if (file.cancelled) {
          return;
        }
        if (client.mode === "browser") {
          const blob = new Blob([file.content], {
            type: format === "json" ? "application/json" : "text/markdown",
          });
          const url = URL.createObjectURL(blob);
          const anchor = document.createElement("a");
          anchor.href = url;
          anchor.download = file.filename;
          anchor.click();
          URL.revokeObjectURL(url);
        }
        showToast(
          file.savedPath ? `${t("toast.saved")}: ${file.savedPath}` : t("toast.saved"),
          "success",
        );
      } catch (error) {
        showToast(t("toast.failed", { message: errorMessage(error) }), "error");
      }
    },
    [showToast, t],
  );
  const handleReuseHistory = useCallback(
    (record: GenerationRecord) => {
      setOriginal(record.originalRequest);
      setHeat(record.heat);
      setResult(null);
      setSections([]);
      resetHistory();
      setFavorite(false);
      setView("workbench");
    },
    [resetHistory],
  );
  const handleSaveAsSkill = useCallback(
    async (generationId: string, metadata: SaveSkillMetadata) => {
      const skillId = await client.saveGenerationAsSkill(generationId, metadata);
      const payload = await client.initialize();
      setSkills(payload.skills);
      showToast(t("history.recipeSaved"), "success");
      return skillId;
    },
    [showToast, t],
  );

  const handleLocaleChange = useCallback(
    async (nextLocale: Locale) => {
      const nextSettings = { ...settings, locale: nextLocale };
      setLocale(nextLocale);
      setSettings(nextSettings);
      await client.saveSettings(nextSettings);
    },
    [client, setLocale, settings],
  );
  const handleSaveSettings = useCallback(
    async (next: AppSettings) => {
      await client.saveSettings(next);
      setSettings(next);
      if (next.locale !== settings.locale) setLocale(next.locale);
      showToast(t("toast.saved"), "success");
    },
    [setLocale, settings.locale, showToast, t],
  );

  const handleClearData = useCallback(async () => {
    await client.clearAllData();
    const payload = await client.initialize();
    setProjects([]);
    setActiveProject(null);
    setContext(null);
    setHistory([]);
    setProviders([]);
    setSkills(payload.skills);
    setSettings(payload.settings);
    setTargetTitle(null);
    setResult(null);
    setSections([]);
    resetHistory();
    setFavorite(false);
    setView("workbench");
    showToast(t("settings.cleared"), "success");
  }, [resetHistory, showToast, t]);

  const openAgent = useCallback(async () => {
    if (!result) return;
    activeAgentRequest.current = null;
    setAgentOutput("");
    setAgentState({ preview: null, error: null, running: false, cancelling: false, finished: null });
    try {
      const preview = await client.previewAgentCommand(result.prompt);
      setAgentState({ preview, error: null, running: false, cancelling: false, finished: null });
    } catch (error) {
      setAgentState({
        preview: null,
        error: errorMessage(error),
        running: false,
        cancelling: false,
        finished: null,
      });
    }
  }, [result]);

  const confirmAgent = useCallback(async () => {
    if (!agentState?.preview) return;
    activeAgentRequest.current = agentState.preview.requestId;
    setAgentOutput("");
    setAgentState((current) =>
      current ? { ...current, running: true, cancelling: false, error: null } : current,
    );
    try {
      const finished = await client.runAgent(
        agentState.preview.requestId,
        agentState.preview.digest,
      );
      setAgentState((current) =>
        current ? { ...current, running: false, cancelling: false, finished } : current,
      );
      activeAgentRequest.current = null;
    } catch (error) {
      setAgentState((current) =>
        current
          ? { ...current, running: false, cancelling: false, error: errorMessage(error) }
          : current,
      );
      activeAgentRequest.current = null;
    }
  }, [agentState]);

  const cancelAgent = useCallback(async () => {
    if (!agentState?.preview || !agentState.running || agentState.cancelling) return;
    setAgentState((current) =>
      current ? { ...current, cancelling: true, error: null } : current,
    );
    try {
      const requested = await client.cancelAgent(agentState.preview.requestId);
      if (!requested) {
        setAgentState((current) =>
          current ? { ...current, cancelling: false } : current,
        );
      }
    } catch (error) {
      setAgentState((current) =>
        current
          ? { ...current, cancelling: false, error: errorMessage(error) }
          : current,
      );
    }
  }, [agentState]);

  const finishOnboarding = useCallback(async () => {
    const next = { ...settings, onboardingComplete: true };
    setSettings(next);
    setShowOnboarding(false);
    setView("workbench");
    await client.saveSettings(next);
  }, [settings]);

  const activeSkills = useMemo(() => {
    const excluded = new Set(
      excludedSkillIds.filter((skillId) => !selectedSkillIds.includes(skillId)),
    );
    const available = skills.filter(
      (skill) => skill.enabled && !excluded.has(skill.id),
    );
    const chosen: SkillRecord[] = [];
    const seen = new Set<string>();
    const manual = selectedSkillIds
      .map((skillId) => available.find((skill) => skill.id === skillId))
      .filter((skill): skill is SkillRecord => Boolean(skill))
      .sort((left, right) => left.priority - right.priority);
    for (const skill of manual) {
      if (!seen.has(skill.id)) {
        chosen.push(skill);
        seen.add(skill.id);
      }
    }
    for (const skill of autoMatchedSkills(original, available)) {
      if (!seen.has(skill.id)) {
        chosen.push(skill);
        seen.add(skill.id);
      }
    }
    const fallback = available.find((skill) => skill.id === "builtin-pstack");
    if (fallback && !seen.has(fallback.id)) {
      chosen.push(fallback);
      seen.add(fallback.id);
    }
    return chosen;
  }, [excludedSkillIds, original, selectedSkillIds, skills]);

  if (showOnboarding) {
    return (
      <Onboarding
        browserMode={initial.mode === "browser"}
        project={activeProject}
        context={context}
        onChooseProject={async (path) => {
          await registerAndScan(path);
        }}
        onUseDemo={handleUseDemo}
        onDetectOllama={handleDetectOllama}
        onUseOllama={handleUseOllama}
        onGenerateFirst={async (request) => runGenerate(request, "standard")}
        onFinish={() => void finishOnboarding()}
      />
    );
  }

  return (
    <div className={`app-shell ${sidebarCollapsed ? "sidebar-collapsed" : ""}`}>
      <Topbar
        project={activeProject}
        context={context}
        providers={providers}
        sidebarCollapsed={sidebarCollapsed}
        onToggleSidebar={() => setSidebarCollapsed((value) => !value)}
        onOpenProject={() => setProjectModalOpen(true)}
        onOpenOrb={() => {
          if (client.mode === "desktop") {
            void client.showOrbWindow().catch((error: unknown) => {
              showToast(t("toast.failed", { message: errorMessage(error) }), "error");
            });
          } else {
            setBrowserOrbOpen(true);
          }
        }}
      />
      <Sidebar
        view={view}
        onViewChange={setView}
        project={activeProject}
        context={context}
        activeSkills={activeSkills}
        collapsed={sidebarCollapsed}
        onOpenProject={() => setProjectModalOpen(true)}
      />

      <main className="app-main">
        {view === "workbench" && (
          <Workbench
            project={activeProject}
            context={context}
            original={original}
            onOriginalChange={handleOriginalChange}
            heat={heat}
            onHeatChange={setHeat}
            skills={skills}
            selectedSkillIds={selectedSkillIds}
            excludedSkillIds={excludedSkillIds}
            activeSkills={activeSkills}
            onSkillToggle={(skillId, selected) =>
              setSelectedSkillIds((current) =>
                selected
                  ? [...new Set([...current, skillId])]
                  : current.filter((id) => id !== skillId),
              )
            }
            onSkillExcludeChange={(skillId, excluded) =>
              setExcludedSkillIds((current) =>
                excluded
                  ? [...new Set([...current, skillId])]
                  : current.filter((id) => id !== skillId),
              )
            }
            onClearSkillSelection={() => {
              setSelectedSkillIds([]);
              setExcludedSkillIds([]);
            }}
            result={result}
            sections={sections}
            generating={generating}
            streamingText={streamingText}
            streamingPhase={streamingPhase}
            filling={filling}
            favorite={favorite}
            providers={providers}
            targetTitle={targetTitle}
            canUndo={historyDepth.undo > 0}
            canRedo={historyDepth.redo > 0}
            onGenerate={() => void runGenerate(original, heat)}
            onSectionChange={handleSectionChange}
            onToggleLock={handleToggleLock}
            onUndo={handleUndo}
            onRedo={handleRedo}
            onApplyGlossary={handleGlossaryReplacement}
            onFillGaps={() => void handleFill()}
            onCopy={() => void doCopy()}
            onInject={() => void doInject()}
            onFavorite={() => void handleFavorite()}
            onAgent={() => void openAgent()}
            onOpenModels={() => setView("models")}
            onTranscribeAudio={handleTranscribeAudio}
            skillSuggestion={skillSuggestion}
            installingSuggestion={installingSuggestion}
            onInstallSuggestion={(item) => void handleInstallSuggestion(item)}
            onDismissSuggestion={() => setSkillSuggestion(null)}
            onOpenSuggestionUrl={(url) => void handleOpenMarketUrl(url)}
          />
        )}
        {view === "context" && (
          <ContextView
            context={context}
            refreshing={refreshing}
            onRefresh={() => void handleRefreshContext()}
            onSave={handleSaveContext}
          />
        )}
        {view === "skills" && (
          <SkillsView
            skills={skills}
            onToggle={handleSkillToggle}
            onImport={handleSkillImport}
            onDelete={handleSkillDelete}
            onMove={handleSkillMove}
          />
        )}
        {view === "market" && (
          <SkillMarketView
            onLoad={handleListMarketSkills}
            onSearch={handleSearchMarketSkills}
            onOpenUrl={handleOpenMarketUrl}
            onImport={(url, onProgress) =>
              handleSkillImport("github", url, undefined, onProgress)
            }
            onCopy={async (text) => client.copyText(text)}
          />
        )}
        {view === "models" && (
          <ModelsView
            providers={providers}
            onSave={handleSaveProvider}
            onDelete={handleDeleteProvider}
            onDetectOllama={handleDetectOllama}
            onListModels={handleListProviderModels}
            onTest={handleTestProvider}
            loadUsage={loadUsage}
          />
        )}
        {view === "history" && (
          <HistoryView
            history={history}
            projects={projects}
            onSearch={handleSearchHistory}
            onToggleFavorite={handleToggleHistoryFavorite}
            onDelete={handleDeleteHistory}
            onExport={handleExportHistory}
            onReuse={handleReuseHistory}
            onSaveAsSkill={handleSaveAsSkill}
          />
        )}
        {view === "settings" && (
          <SettingsView
            settings={settings}
            projectCount={projects.length}
            onChangeLocale={(next) => void handleLocaleChange(next)}
            onSave={handleSaveSettings}
            onClearData={handleClearData}
          />
        )}
      </main>

      {projectModalOpen && (
        <ProjectModal
          projects={projects}
          activeProjectId={activeProject?.id}
          onClose={() => setProjectModalOpen(false)}
          onSelect={selectProject}
          onRegister={handleRegisterProject}
          onPin={handlePin}
          onRemove={handleRemoveProject}
          onDetect={handleDetect}
        />
      )}

      {agentState && (
        <AgentModal
          preview={agentState.preview}
          error={agentState.error}
          running={agentState.running}
          cancelling={agentState.cancelling}
          finished={agentState.finished}
          liveOutput={agentOutput}
          onConfirm={() => void confirmAgent()}
          onCancel={() => void cancelAgent()}
          onClose={() => {
            if (agentState.running) return;
            activeAgentRequest.current = null;
            setAgentState(null);
          }}
        />
      )}

      {toast && (
        <div className={`toast toast-${toast.tone}`} role="status" key={toast.id}>
          {toast.tone === "success" ? (
            <CheckCircle2 size={16} />
          ) : toast.tone === "error" || toast.tone === "warning" ? (
            <AlertCircle size={16} />
          ) : (
            <Info size={16} />
          )}
          <span>{toast.message}</span>
          <button type="button" aria-label={t("common.close")} onClick={() => setToast(null)}>
            <X size={14} />
          </button>
        </div>
      )}
      {browserOrbOpen && client.mode === "browser" && (
        <div className="orb-embed-layer">
          <PromptOrb
            mode="embedded"
            expanded
            locale={locale}
            context={{
              projectName: activeProject?.name ?? null,
              modelName: providers.find((provider) => provider.enabled)?.displayName ?? null,
              locale,
            }}
            onExpandedChange={() => undefined}
            onClose={() => setBrowserOrbOpen(false)}
            onTranscribeAudio={handleTranscribeAudio}
            onSubmit={async (input: OrbPromptInput) => {
              setShowOnboarding(false);
              setView("workbench");
              setOriginal(input.request);
              setHeat(input.heat);
              if (input.autoGenerate) {
                const ok = await runGenerate(input.request, input.heat);
                if (!ok) throw new Error("Orb generation failed");
              } else {
                showToast(t("orb.brought"), "success");
              }
              setBrowserOrbOpen(false);
            }}
          />
        </div>
      )}
      {draggingFolder && (
        <div className="drop-overlay" role="status">
          <FolderOpen size={26} />
          <strong>{t("project.dropHint")}</strong>
        </div>
      )}
    </div>
  );
}

function sortProjects(projects: ProjectSummary[]): ProjectSummary[] {
  return [...projects].sort(
    (left, right) =>
      Number(right.pinned) - Number(left.pinned) ||
      right.lastOpenedAt.localeCompare(left.lastOpenedAt),
  );
}

function loadRecipePreferences(): { pinned: string[]; excluded: string[] } {
  try {
    const raw = window.localStorage.getItem(PINNED_RECIPES_STORAGE_KEY);
    if (!raw) return { pinned: [], excluded: [] };
    const parsed = JSON.parse(raw) as unknown;
    const source =
      parsed && typeof parsed === "object" && !Array.isArray(parsed)
        ? (parsed as { pinned?: unknown; excluded?: unknown })
        : { pinned: parsed, excluded: [] };
    const clean = (value: unknown) =>
      Array.isArray(value)
        ? value.filter((item): item is string => typeof item === "string").slice(0, 50)
        : [];
    const pinned = clean(source.pinned);
    const excluded = clean(source.excluded).filter((id) => !pinned.includes(id));
    return { pinned, excluded };
  } catch {
    return { pinned: [], excluded: [] };
  }
}

function span_next_active(
  remaining: ProjectSummary[],
  setActiveProject: (project: ProjectSummary | null) => void,
  setContext: (context: ContextSnapshot | null) => void,
  setResult: (result: GenerateResult | null) => void,
  setSections: (sections: PromptSectionValue[]) => void,
  cc: typeof client,
): void {
  const next = remaining[0] ?? null;
  setActiveProject(next);
  setResult(null);
  setSections([]);
  if (!next) {
    setContext(null);
    return;
  }
  void cc
    .getContext(next.id)
    .then((snapshot) => setContext(snapshot))
    .catch(() => setContext(null));
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (
    typeof error === "object" &&
    error !== null &&
    "message" in error &&
    typeof error.message === "string"
  ) {
    return error.message;
  }
  return String(error ?? "Unknown error");
}

