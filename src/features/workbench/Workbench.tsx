import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Bookmark,
  Check,
  ChevronDown,
  ChevronUp,
  ClipboardPaste,
  Copy,
  ExternalLink,
  Flame,
  Lock,
  ListFilter,
  Mic,
  MicOff,
  Play,
  Quote,
  Redo2,
  Search,
  Sparkles,
  Star,
  Undo2,
  Unlock,
  WandSparkles,
  X,
} from "lucide-react";
import { useI18n } from "../../i18n";
import { missingMessages } from "../../lib/prompt-utils";
import { autoMatchedSkills } from "../../lib/skill-intent";
import {
  speechRecordingSupported,
  startVoiceRecording,
  voiceErrorMessage,
  type VoiceRecorder,
} from "../../lib/speech";
import { GlossaryPanel } from "./GlossaryPanel";
import type {
  Citation,
  ContextSnapshot,
  GenerateResult,
  HeatLevel,
  MarketSkill,
  ProjectSummary,
  PromptSectionValue,
  ProviderConfig,
  SkillRecord,
  SpeechResult,
} from "../../lib/types";

interface WorkbenchProps {
  project: ProjectSummary | null;
  context: ContextSnapshot | null;
  original: string;
  onOriginalChange: (value: string) => void;
  heat: HeatLevel;
  onHeatChange: (heat: HeatLevel) => void;
  skills: SkillRecord[];
  selectedSkillIds: string[];
  excludedSkillIds: string[];
  activeSkills: SkillRecord[];
  onSkillToggle: (skillId: string, selected: boolean) => void;
  onSkillExcludeChange: (skillId: string, excluded: boolean) => void;
  onClearSkillSelection: () => void;
  result: GenerateResult | null;
  sections: PromptSectionValue[];
  generating: boolean;
  streamingText?: string;
  streamingPhase?: string;
  filling: boolean;
  favorite: boolean;
  providers: ProviderConfig[];
  targetTitle?: string | null;
  canUndo: boolean;
  canRedo: boolean;
  onGenerate: () => void;
  onSectionChange: (key: PromptSectionValue["key"], body: string) => void;
  onToggleLock: (key: PromptSectionValue["key"]) => void;
  onUndo: () => void;
  onRedo: () => void;
  onApplyGlossary: (next: PromptSectionValue[]) => boolean;
  onFillGaps: () => void;
  onCopy: () => void;
  onInject: () => void;
  onFavorite: () => void;
  onAgent: () => void;
  onOpenModels: () => void;
  onTranscribeAudio: (wavBase64: string) => Promise<SpeechResult>;
  skillSuggestion: {
    requestText: string;
    query: string;
    loading: boolean;
    items: MarketSkill[];
  } | null;
  installingSuggestion: boolean;
  onInstallSuggestion: (item: MarketSkill) => void;
  onDismissSuggestion: () => void;
  onOpenSuggestionUrl: (url: string) => void;
}

const HEATS: HeatLevel[] = ["quick", "standard", "deep"];

export function Workbench({
  project,
  context,
  original,
  onOriginalChange,
  heat,
  onHeatChange,
  skills,
  selectedSkillIds,
  excludedSkillIds,
  activeSkills,
  onSkillToggle,
  onSkillExcludeChange,
  onClearSkillSelection,
  result,
  sections,
  generating,
  streamingText,
  streamingPhase,
  filling,
  favorite,
  providers,
  targetTitle,
  canUndo,
  canRedo,
  onGenerate,
  onSectionChange,
  onToggleLock,
  onUndo,
  onRedo,
  onApplyGlossary,
  onFillGaps,
  onCopy,
  onInject,
  onFavorite,
  onAgent,
  onOpenModels,
  onTranscribeAudio,
  skillSuggestion,
  installingSuggestion,
  onInstallSuggestion,
  onDismissSuggestion,
  onOpenSuggestionUrl,
}: WorkbenchProps) {
  const { t, locale } = useI18n();
  const [showAllCitations, setShowAllCitations] = useState(false);
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [voiceState, setVoiceState] = useState<"idle" | "recording" | "transcribing">("idle");
  const [voiceNotice, setVoiceNotice] = useState<string | null>(null);
  const [recipePickerOpen, setRecipePickerOpen] = useState(false);
  const [recipeSearch, setRecipeSearch] = useState("");
  const [recipeCursor, setRecipeCursor] = useState(0);
  const recorder = useRef<VoiceRecorder | null>(null);
  const recipePickerRef = useRef<HTMLDivElement | null>(null);
  const recipeSearchRef = useRef<HTMLInputElement | null>(null);
  const recipeTriggerRef = useRef<HTMLButtonElement | null>(null);
  const originalRef = useRef(original);
  originalRef.current = original;

  useEffect(
    () => () => {
      recorder.current?.cancel();
    },
    [],
  );

  const finishVoice = async () => {
    const active = recorder.current;
    if (!active) return;
    recorder.current = null;
    setVoiceState("transcribing");
    try {
      const recorded = await active.stop();
      if (!recorded || !recorded.wavBase64) {
        setVoiceNotice(t("editor.voiceTooShort"));
        return;
      }
      const result = await onTranscribeAudio(recorded.wavBase64);
      const transcript = result.text.trim();
      if (!transcript) {
        setVoiceNotice(t("editor.voiceEmpty"));
        return;
      }
      const current = originalRef.current.trim();
      onOriginalChange(current ? `${current} ${transcript}` : transcript);
      setVoiceNotice(null);
    } catch (error) {
      setVoiceNotice(voiceErrorMessage(error, t("editor.voiceFailed")));
    } finally {
      setVoiceState("idle");
    }
  };

  const toggleVoice = () => {
    if (voiceState === "recording") {
      void finishVoice();
      return;
    }
    if (voiceState === "transcribing") return;
    if (!speechRecordingSupported()) {
      setVoiceNotice(t("editor.voiceUnavailable"));
      return;
    }
    setVoiceNotice(null);
    void startVoiceRecording({
      maxDurationMs: 60_000,
      onAutoStop: () => {
        void finishVoice();
      },
    })
      .then((active) => {
        recorder.current = active;
        setVoiceState("recording");
      })
      .catch((error) => {
        setVoiceNotice(voiceErrorMessage(error, t("editor.voiceUnavailable")));
        setVoiceState("idle");
      });
  };

  const completeCount = useMemo(
    () => sections.filter((section) => section.body.trim().length > 0).length,
    [sections],
  );
  const enabledSkills = useMemo(() => skills.filter((skill) => skill.enabled), [skills]);
  const manualRecipeIds = useMemo(
    () => new Set(selectedSkillIds),
    [selectedSkillIds],
  );
  const excludedRecipeIds = useMemo(
    () => new Set(excludedSkillIds.filter((skillId) => !manualRecipeIds.has(skillId))),
    [excludedSkillIds, manualRecipeIds],
  );
  const autoRecipeIds = useMemo(
    () => new Set(autoMatchedSkills(original, enabledSkills).map((skill) => skill.id)),
    [enabledSkills, original],
  );
  const filteredRecipes = useMemo(() => {
    const query = recipeSearch.trim().toLowerCase();
    const rank = (skill: SkillRecord) => {
      if (manualRecipeIds.has(skill.id)) return 0;
      if (autoRecipeIds.has(skill.id)) return 1;
      if (skill.id === "builtin-pstack") return 2;
      return 3;
    };
    return [...enabledSkills]
      .sort(
        (left, right) =>
          rank(left) - rank(right) ||
          left.priority - right.priority ||
          left.name.localeCompare(right.name, locale),
      )
      .filter((skill) => {
        if (!query) return true;
        return [
          skill.name,
          skill.description,
          ...skill.triggers,
          ...skill.scenarios,
        ]
          .join(" ")
          .toLowerCase()
          .includes(query);
      });
  }, [autoRecipeIds, enabledSkills, locale, manualRecipeIds, recipeSearch]);
  const pinnedRecipeCount = enabledSkills.filter((skill) =>
    manualRecipeIds.has(skill.id),
  ).length;
  const excludedRecipeCount = enabledSkills.filter((skill) =>
    excludedRecipeIds.has(skill.id),
  ).length;

  const toggleRecipe = (skill: SkillRecord) => {
    const pinned = manualRecipeIds.has(skill.id);
    const automatic =
      autoRecipeIds.has(skill.id) || skill.id === "builtin-pstack";
    const excluded = excludedRecipeIds.has(skill.id);
    if (pinned) {
      onSkillToggle(skill.id, false);
      if (automatic) onSkillExcludeChange(skill.id, true);
      return;
    }
    if (automatic) {
      onSkillExcludeChange(skill.id, !excluded);
      return;
    }
    if (excluded) onSkillExcludeChange(skill.id, false);
    onSkillToggle(skill.id, true);
  };

  useEffect(() => {
    if (!recipePickerOpen) return;
    setRecipeSearch("");
    setRecipeCursor(0);
    const frame = window.requestAnimationFrame(() => recipeSearchRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [recipePickerOpen]);

  useEffect(() => {
    setRecipeCursor(0);
  }, [recipeSearch]);

  useEffect(() => {
    if (!recipePickerOpen) return;
    const handlePointerDown = (event: MouseEvent) => {
      if (
        recipePickerRef.current &&
        event.target instanceof Node &&
        !recipePickerRef.current.contains(event.target)
      ) {
        setRecipePickerOpen(false);
      }
    };
    document.addEventListener("mousedown", handlePointerDown);
    return () => document.removeEventListener("mousedown", handlePointerDown);
  }, [recipePickerOpen]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setRecipePickerOpen((current) => !current);
        return;
      }
      if (event.key === "Escape" && recipePickerOpen) {
        setRecipePickerOpen(false);
        recipeTriggerRef.current?.focus();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [recipePickerOpen]);

  useEffect(() => {
    if (!recipePickerOpen) return;
    const active = document.querySelector<HTMLElement>(
      `[data-recipe-index="${recipeCursor}"]`,
    );
    active?.scrollIntoView({ block: "nearest" });
  }, [recipeCursor, recipePickerOpen]);

  const missing = useMemo(
    () => (result ? missingMessages(result.score, locale) : []),
    [locale, result],
  );
  const activeProvider = providers.find((provider) => provider.enabled);
  const usageLabel =
    result?.usage.kind === "model"
      ? result.usage.estimatedCost != null
        ? `${result.usage.currency ?? "USD"} ${result.usage.estimatedCost.toFixed(4)}`
        : "model"
      : t("editor.offlineUsage");

  return (
    <div className="view-shell workbench-view">
      <div className="view-heading workbench-heading">
        <div>
          <div className="eyebrow">{t("hero.kicker")}</div>
          <h1>{t("hero.title")}</h1>
          <p>{t("hero.subtitle")}</p>
        </div>
        <div className="heading-actions">
          <button
            type="button"
            className={`mode-card ${activeProvider ? "connected" : ""}`}
            onClick={onOpenModels}
          >
            <span className="mode-card-dot" />
            <span>
              <strong>{activeProvider?.displayName ?? t("top.offline")}</strong>
              <small>{activeProvider?.modelName ?? t("models.offlineNote")}</small>
            </span>
          </button>
        </div>
      </div>

      <div className="workbench-layout">
        <section className="workbench-center">
          <div className="request-panel panel">
            <div className="request-label-row">
              <label htmlFor="request-input" className="section-kicker">
                {t("request.label")}
              </label>
              <div className="request-label-actions">
                <button
                  type="button"
                  className={`voice-button ${voiceState === "recording" ? "listening" : ""}`}
                  aria-label={voiceState === "recording" ? t("editor.voiceStop") : t("editor.voiceStart")}
                  aria-pressed={voiceState === "recording"}
                  disabled={voiceState === "transcribing"}
                  onClick={toggleVoice}
                >
                  {voiceState === "transcribing" ? (
                    <span className="spinner" aria-hidden="true" />
                  ) : voiceState === "recording" ? (
                    <MicOff size={13} />
                  ) : (
                    <Mic size={13} />
                  )}
                </button>
                <div className="heat-switch" role="group" aria-label="Heat level">
                  {HEATS.map((item) => (
                    <button
                      type="button"
                      key={item}
                      className={heat === item ? "active" : ""}
                      onClick={() => onHeatChange(item)}
                    >
                      {t(`heat.${item}.short`)}
                    </button>
                  ))}
                </div>
              </div>
            </div>
            <div className="request-input-row">
              <textarea
                id="request-input"
                value={original}
                rows={1}
                placeholder={t("request.placeholder")}
                onChange={(event) => onOriginalChange(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.shiftKey) {
                    event.preventDefault();
                    if (!generating && project) onGenerate();
                  }
                }}
              />
              <button
                type="button"
                className="primary-button forge-button"
                disabled={generating || !project || !original.trim()}
                onClick={onGenerate}
              >
                {generating ? (
                  <span className="spinner" aria-hidden="true" />
                ) : (
                  <Flame size={16} />
                )}
                {generating ? t("request.generating") : t("request.generate")}
              </button>
            </div>
            <div className="request-foot">
              <span className="mono">{t("request.hotkeyLine")}</span>
              <span>{t(`heat.${heat}.hint`)}</span>
            </div>
            {voiceState === "recording" && (
              <div className="voice-notice" role="status">
                {t("editor.voiceRecording")}
              </div>
            )}
            {voiceState === "transcribing" && (
              <div className="voice-notice" role="status">
                {t("editor.voiceTranscribing")}
              </div>
            )}
            {voiceState === "idle" && voiceNotice && (
              <div className="voice-notice" role="status">
                {voiceNotice}
              </div>
            )}
            {skillSuggestion && (
              <div className="skill-suggestion" role="status">
                <div className="skill-suggestion-head">
                  <Sparkles size={15} aria-hidden="true" />
                  <span>{t("suggest.title")}</span>
                  <button
                    type="button"
                    className="icon-button skill-suggestion-close"
                    aria-label={t("suggest.dismiss")}
                    title={t("suggest.dismiss")}
                    onClick={onDismissSuggestion}
                  >
                    <X size={14} />
                  </button>
                </div>
                {skillSuggestion.loading ? (
                  <div className="skill-suggestion-loading">
                    <span className="spinner" aria-hidden="true" />
                    <span>{t("suggest.searching")}</span>
                  </div>
                ) : skillSuggestion.items.length === 0 ? (
                  <p className="skill-suggestion-lead">{t("suggest.empty")}</p>
                ) : (
                  <>
                    <p className="skill-suggestion-lead">{t("suggest.lead")}</p>
                    <div className="skill-suggestion-list">
                      {skillSuggestion.items.map((item) => (
                        <div className="skill-suggestion-item" key={item.id}>
                          <div className="skill-suggestion-info">
                            <strong>{item.repo}</strong>
                            <span className="market-stat star">
                              <Star size={12} aria-hidden="true" />
                              {item.stars.toLocaleString(locale)}
                            </span>
                            <p lang={locale === "zh-CN" ? "zh-CN" : "en"}>
                              {locale === "zh-CN" ? item.descriptionZh : item.descriptionEn}
                            </p>
                          </div>
                          <div className="skill-suggestion-actions">
                            <button
                              type="button"
                              className="primary-button"
                              disabled={installingSuggestion}
                              onClick={() => onInstallSuggestion(item)}
                            >
                              {installingSuggestion ? t("suggest.installing") : t("suggest.install")}
                            </button>
                            <button
                              type="button"
                              className="icon-button"
                              aria-label={t("market.open")}
                              title={t("market.open")}
                              onClick={() => onOpenSuggestionUrl(item.url)}
                            >
                              <ExternalLink size={14} />
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  </>
                )}
              </div>
            )}
            <div className="recipe-picker" ref={recipePickerRef}>
              <div className="recipe-picker-row">
                <span className="section-kicker">{t("editor.recipePicker")}</span>
                <div className="recipe-active-list">
                  {activeSkills.length === 0 ? (
                    <span className="recipe-none">{t("editor.recipeNone")}</span>
                  ) : (
                    activeSkills.map((skill) => {
                      const manual = manualRecipeIds.has(skill.id);
                      const automatic = !manual && autoRecipeIds.has(skill.id);
                      if (manual) {
                        return (
                          <button
                            type="button"
                            key={skill.id}
                            className="recipe-chip selected manual"
                            aria-label={t("editor.recipeUnpin", { name: skill.name })}
                            onClick={() => onSkillToggle(skill.id, false)}
                          >
                            <Check size={12} />
                            <span>{skill.name}</span>
                            <X size={11} />
                          </button>
                        );
                      }
                      return (
                        <button
                          type="button"
                          key={skill.id}
                          className={`recipe-chip active ${automatic ? "auto" : "default"}`}
                          aria-label={t("editor.recipeDisable", { name: skill.name })}
                          onClick={() => onSkillExcludeChange(skill.id, true)}
                        >
                          {automatic ? <Sparkles size={12} /> : <Flame size={12} />}
                          <span>{skill.name}</span>
                          <span className="recipe-source">
                            {t(
                              automatic
                                ? "editor.recipeAutoBadge"
                                : "editor.recipeDefaultBadge",
                            )}
                          </span>
                          <X size={11} />
                        </button>
                      );
                    })
                  )}
                </div>
                <button
                  ref={recipeTriggerRef}
                  type="button"
                  className={`recipe-picker-trigger ${recipePickerOpen ? "open" : ""}`}
                  aria-expanded={recipePickerOpen}
                  aria-controls="recipe-picker-panel"
                  onClick={() => setRecipePickerOpen((current) => !current)}
                >
                  <ListFilter size={14} />
                  <span>{t("editor.recipeChoose")}</span>
                  <span className="recipe-trigger-count">{activeSkills.length}</span>
                  <kbd>Ctrl K</kbd>
                </button>
              </div>

              {recipePickerOpen && (
                <div
                  id="recipe-picker-panel"
                  className="recipe-picker-panel"
                  role="region"
                  aria-label={t("editor.recipeChoose")}
                >
                  <div className="recipe-picker-toolbar">
                    <div className="recipe-search-box">
                      <Search size={15} aria-hidden="true" />
                      <input
                        ref={recipeSearchRef}
                        value={recipeSearch}
                        placeholder={t("editor.recipeSearch")}
                        aria-label={t("editor.recipeSearch")}
                        autoComplete="off"
                        spellCheck={false}
                        onChange={(event) => setRecipeSearch(event.target.value)}
                        onKeyDown={(event) => {
                          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                            event.preventDefault();
                            if (filteredRecipes.length === 0) return;
                            const delta = event.key === "ArrowDown" ? 1 : -1;
                            setRecipeCursor((current) => {
                              const next = current + delta;
                              if (next < 0) return filteredRecipes.length - 1;
                              if (next >= filteredRecipes.length) return 0;
                              return next;
                            });
                          } else if (event.key === "Home" || event.key === "End") {
                            event.preventDefault();
                            if (filteredRecipes.length === 0) return;
                            setRecipeCursor(
                              event.key === "Home" ? 0 : filteredRecipes.length - 1,
                            );
                          } else if (event.key === "Enter") {
                            const skill = filteredRecipes[recipeCursor];
                            if (!skill) return;
                            event.preventDefault();
                            toggleRecipe(skill);
                          }
                        }}
                      />
                    </div>
                    <span className="recipe-status-count">
                      {t("editor.recipeStatusCount", {
                        pinned: pinnedRecipeCount,
                        excluded: excludedRecipeCount,
                      })}
                    </span>
                    {(pinnedRecipeCount > 0 || excludedRecipeCount > 0) && (
                      <button
                        type="button"
                        className="ghost-button recipe-clear-button"
                        onClick={onClearSkillSelection}
                      >
                        {t("editor.recipeClear")}
                      </button>
                    )}
                    <button
                      type="button"
                      className="primary-button recipe-done-button"
                      onClick={() => setRecipePickerOpen(false)}
                    >
                      {t("editor.recipeDone")}
                    </button>
                  </div>

                  {filteredRecipes.length === 0 ? (
                    <div className="recipe-picker-empty">{t("editor.recipeEmpty")}</div>
                  ) : (
                    <div
                      className="recipe-option-list"
                      role="listbox"
                      aria-multiselectable="true"
                    >
                      {filteredRecipes.map((skill, index) => {
                        const pinned = manualRecipeIds.has(skill.id);
                        const automatic = autoRecipeIds.has(skill.id);
                        const fallback = skill.id === "builtin-pstack" && !automatic;
                        const excluded = excludedRecipeIds.has(skill.id);
                        const selected =
                          pinned || ((automatic || fallback) && !excluded);
                        return (
                          <button
                            type="button"
                            key={skill.id}
                            role="option"
                            aria-selected={selected}
                            tabIndex={-1}
                            data-recipe-index={index}
                            className={`recipe-option ${selected ? "selected" : ""} ${
                              index === recipeCursor ? "cursor" : ""
                            } ${excluded ? "off" : ""}`}
                            onMouseEnter={() => setRecipeCursor(index)}
                            onClick={() => toggleRecipe(skill)}
                          >
                            <span className="recipe-check" aria-hidden="true">
                              {selected ? <Check size={13} /> : null}
                            </span>
                            <span className="recipe-option-body">
                              <span className="recipe-option-title">
                                <strong>{skill.name}</strong>
                                {pinned && (
                                  <span className="recipe-badge manual">
                                    {t("editor.recipeManualBadge")}
                                  </span>
                                )}
                                {automatic && (
                                  <span className="recipe-badge auto">
                                    <Sparkles size={10} />
                                    {t("editor.recipeAutoBadge")}
                                  </span>
                                )}
                                {fallback && (
                                  <span className="recipe-badge default">
                                    <Flame size={10} />
                                    {t("editor.recipeDefaultBadge")}
                                  </span>
                                )}
                                {excluded && (
                                  <span className="recipe-badge off">
                                    {t("editor.recipeOffBadge")}
                                  </span>
                                )}
                              </span>
                              <span className="recipe-option-description">
                                {skill.description}
                              </span>
                            </span>
                          </button>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}
            </div>
          </div>

          <div className="editor-panel panel">
            <div className="panel-heading editor-heading">
              <div>
                <span className="section-kicker">{t("editor.title")}</span>
                <span className="panel-subtle">{t("editor.saved")}</span>
              </div>
              <div className="editor-heading-tools">
                <button
                  type="button"
                  className="icon-button subtle"
                  aria-label={t("editor.undo")}
                  disabled={!canUndo}
                  onClick={onUndo}
                >
                  <Undo2 size={14} />
                </button>
                <button
                  type="button"
                  className="icon-button subtle"
                  aria-label={t("editor.redo")}
                  disabled={!canRedo}
                  onClick={onRedo}
                >
                  <Redo2 size={14} />
                </button>
                <span className={`completeness ${completeCount === 6 ? "ok" : ""}`}>
                  {completeCount === 6
                    ? t("editor.complete", { count: completeCount })
                    : t("editor.incomplete", { count: completeCount })}
                </span>
              </div>
            </div>

            {generating && (
              <div className="stream-banner" role="status">
                <span className="spinner" aria-hidden="true" />
                <span>
                  {t("editor.streaming", {
                    phase: streamingPhase ?? heat,
                  })}
                </span>
              </div>
            )}
            {generating && streamingText ? (
              <pre className="stream-preview">{streamingText}</pre>
            ) : !result ? (
              <div className="editor-empty">
                <div className="editor-empty-mark">
                  <Sparkles size={22} />
                </div>
                <h3>{t("editor.noResultTitle")}</h3>
                <p>{t("editor.noResultBody")}</p>
                {context && (
                  <div className="editor-empty-facts">
                    <span>
                      {context.card.techStack.framework} · {context.card.techStack.language}
                    </span>
                    <span>{context.card.scanStats.indexed} files</span>
                    <span>{context.redactions.length} redactions</span>
                  </div>
                )}
              </div>
            ) : (
              <div className="section-stack">
                {sections.map((section, index) => {
                  const isCollapsed = Boolean(collapsed[section.key]);
                  return (
                    <article
                      key={section.key}
                      className={`prompt-section ${section.locked ? "locked" : ""} ${
                        isCollapsed ? "collapsed" : ""
                      }`}
                    >
                      <header className="prompt-section-head">
                        <div className="section-title">
                          <span className="section-number">
                            {String(index + 1).padStart(2, "0")}
                          </span>
                          <h3>{section.title}</h3>
                        </div>
                        <div className="section-tools">
                          <button
                            type="button"
                            className={`lock-button ${section.locked ? "active" : ""}`}
                            aria-label={
                              section.locked ? t("editor.lockedHint") : t("editor.unlockHint")
                            }
                            onClick={() => onToggleLock(section.key)}
                          >
                            {section.locked ? <Lock size={13} /> : <Unlock size={13} />}
                            <span>{section.locked ? t("editor.locked") : t("editor.unlocked")}</span>
                          </button>
                          <button
                            type="button"
                            className="icon-button subtle"
                            aria-label={
                              isCollapsed ? t("editor.expand") : t("editor.collapse")
                            }
                            onClick={() =>
                              setCollapsed((current) => ({
                                ...current,
                                [section.key]: !current[section.key],
                              }))
                            }
                          >
                            {isCollapsed ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
                          </button>
                        </div>
                      </header>
                      {!isCollapsed && (
                        <textarea
                          className="section-editor"
                          aria-label={section.title}
                          value={section.body}
                          rows={Math.min(8, Math.max(2, Math.ceil(section.body.length / 62)))}
                          onChange={(event) =>
                            onSectionChange(section.key, event.target.value)
                          }
                        />
                      )}
                    </article>
                  );
                })}
                <div className="editor-footer">
                  {t("editor.footer", {
                    citations: result.citations.length,
                    redactions: result.redactions.length,
                    usage: usageLabel,
                  })}
                  {result.changeNotes.length > 0 && (
                    <details className="change-notes">
                      <summary>
                        {t("editor.changeNotes", {
                          count: result.changeNotes.length,
                        })}
                      </summary>
                      <ul>
                        {result.changeNotes.map((note, index) => (
                          <li key={`${index}-${note.slice(0, 24)}`}>{note}</li>
                        ))}
                      </ul>
                    </details>
                  )}
                </div>
                {result.warnings.length > 0 && (
                  <div className="warning-list">
                    {result.warnings.map((warning) => (
                      <div className="warning-row" key={warning}>
                        <AlertTriangle size={14} />
                        <span>{warning}</span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
        </section>

        <aside className="workbench-rail">
          <div className="panel citations-panel">
            <div className="panel-heading">
              <div>
                <span className="section-kicker">{t("refs.title")}</span>
              </div>
              <span className="accent-count">
                {t("refs.count", { count: result?.citations.length ?? 0 })}
              </span>
            </div>
            {result?.citations.length ? (
              <>
                <div className="citation-list">
                  {(showAllCitations ? result.citations : result.citations.slice(0, 3)).map(
                    (citation) => (
                      <CitationItem
                        key={citation.relativePath}
                        citation={citation}
                        showExcerpt={showAllCitations}
                      />
                    ),
                  )}
                </div>
                <button
                  type="button"
                  className="ghost-button full-width"
                  onClick={() => setShowAllCitations((value) => !value)}
                >
                  <Quote size={13} />
                  {showAllCitations ? t("refs.close") : t("refs.open")}
                </button>
              </>
            ) : (
              <div className="rail-empty">
                <Quote size={19} />
                <p>{result ? t("refs.empty") : t("editor.noResultBody")}</p>
              </div>
            )}
          </div>

          <div className="panel score-panel">
            <div className="panel-heading">
              <span className="section-kicker">{t("score.title")}</span>
              <span className="score-total">
                {result ? `${result.score.total} / 40` : "-- / 40"}
              </span>
            </div>
            {result ? (
              <>
                <ScoreRow
                  label={t("score.goal")}
                  value={result.score.goalClarity}
                  tone="goal"
                />
                <ScoreRow
                  label={t("score.context")}
                  value={result.score.contextSufficiency}
                  tone="context"
                />
                <ScoreRow
                  label={t("score.constraints")}
                  value={result.score.constraintCompleteness}
                  tone="constraints"
                />
                <ScoreRow
                  label={t("score.acceptance")}
                  value={result.score.acceptanceTestability}
                  tone="acceptance"
                />
                {missing.length > 0 ? (
                  <div className="missing-box">
                    <AlertTriangle size={13} />
                    <span>{t("score.missing", { items: missing.slice(0, 2).join("；") })}</span>
                  </div>
                ) : (
                  <div className="ready-box">
                    <Check size={13} />
                    <span>{t("score.ready")}</span>
                  </div>
                )}
                <button
                  type="button"
                  className="secondary-button full-width"
                  disabled={filling}
                  onClick={onFillGaps}
                >
                  <WandSparkles size={14} />
                  {filling ? t("score.filling") : t("score.fill")}
                </button>
              </>
            ) : (
              <div className="score-placeholder">
                <div className="score-ghost-row" />
                <div className="score-ghost-row short" />
                <div className="score-ghost-row" />
                <div className="score-ghost-row medium" />
              </div>
            )}
          </div>

          {result && (
            <GlossaryPanel
              sections={sections}
              onApplyReplacement={onApplyGlossary}
            />
          )}

          <div className="panel publish-panel">
            <span className="section-kicker">{t("publish.title")}</span>
            <div className="publish-grid">
              <button
                type="button"
                className="primary-button"
                disabled={!result}
                onClick={onCopy}
              >
                <Copy size={15} />
                {t("publish.copy")}
              </button>
              <button
                type="button"
                className="secondary-button"
                disabled={!result}
                onClick={onInject}
              >
                <ClipboardPaste size={15} />
                {t("publish.inject")}
              </button>
            </div>
            <p className="publish-note">
              {t("publish.injectNote", {
                target: targetTitle || t("publish.noTarget"),
              })}
            </p>
            <div className="publish-secondary">
              <button
                type="button"
                className={`secondary-button ${favorite ? "selected" : ""}`}
                disabled={!result}
                onClick={onFavorite}
              >
                <Bookmark size={14} />
                {favorite ? t("publish.favorited") : t("publish.favorite")}
              </button>
              <button
                type="button"
                className="secondary-button"
                disabled={!result}
                onClick={onAgent}
              >
                <Play size={14} />
                {t("publish.agent")}
              </button>
            </div>
          </div>
        </aside>
      </div>
    </div>
  );
}

function CitationItem({
  citation,
  showExcerpt,
}: {
  citation: Citation;
  showExcerpt: boolean;
}) {
  const { t } = useI18n();
  return (
    <article className={`citation-item ${showExcerpt ? "show-excerpt" : ""}`}>
      <div className="citation-path mono">{citation.relativePath}</div>
      <div className="citation-meta">
        {t("refs.line", {
          symbol: citation.symbol ?? "file",
          start: citation.startLine,
          end: citation.endLine,
          score: citation.score.toFixed(2),
        })}
      </div>
      <pre>{citation.excerpt}</pre>
    </article>
  );
}

function ScoreRow({
  label,
  value,
  tone,
}: {
  label: string;
  value: number;
  tone: "goal" | "context" | "constraints" | "acceptance";
}) {
  return (
    <div className="score-row">
      <span>{label}</span>
      <div className="score-track" aria-hidden="true">
        <div className={`score-fill ${tone}`} style={{ width: `${value * 10}%` }} />
      </div>
      <strong>{value}</strong>
    </div>
  );
}

