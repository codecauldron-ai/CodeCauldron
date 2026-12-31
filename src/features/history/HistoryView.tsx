import { useEffect, useState } from "react";
import {
  Bookmark,
  BookmarkCheck,
  Clock3,
  Copy,
  Download,
  FileJson2,
  FileText,
  PlusCircle,
  Search,
  Sparkles,
  Star,
  Trash2,
} from "lucide-react";
import { useI18n } from "../../i18n";
import type { SaveSkillMetadata } from "../../lib/client";
import {
  HISTORY_PAGE_SIZE,
  appendHistoryPage,
  hasNextHistoryPage,
} from "../../lib/history-utils";
import type {
  GenerationRecord,
  HeatLevel,
  HistoryFilter,
  ProjectSummary,
} from "../../lib/types";

interface HistoryViewProps {
  history: GenerationRecord[];
  projects: ProjectSummary[];
  onSearch: (filter: HistoryFilter) => Promise<GenerationRecord[]>;
  onToggleFavorite: (id: string) => Promise<boolean>;
  onDelete: (id: string) => Promise<void>;
  onExport: (record: GenerationRecord, format: "markdown" | "json") => Promise<void>;
  onReuse: (record: GenerationRecord) => void;
  onSaveAsSkill: (id: string, metadata: SaveSkillMetadata) => Promise<string>;
}

export function HistoryView({
  history,
  projects,
  onSearch,
  onToggleFavorite,
  onDelete,
  onExport,
  onReuse,
  onSaveAsSkill,
}: HistoryViewProps) {
  const { t, locale } = useI18n();
  const [query, setQuery] = useState("");
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [projectFilter, setProjectFilter] = useState("");
  const [modelFilter, setModelFilter] = useState("");
  const [heatFilter, setHeatFilter] = useState<"" | HeatLevel>("");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [records, setRecords] = useState(history);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(history.length === HISTORY_PAGE_SIZE);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [skillRecord, setSkillRecord] = useState<GenerationRecord | null>(null);
  const [recipeName, setRecipeName] = useState("");
  const [recipeDescription, setRecipeDescription] = useState("");
  const [recipeTriggers, setRecipeTriggers] = useState("");
  const [savingSkill, setSavingSkill] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  useEffect(() => {
    if (
      !query.trim() &&
      !favoritesOnly &&
      !projectFilter &&
      !modelFilter &&
      !heatFilter &&
      !dateFrom &&
      !dateTo
    ) {
      setRecords(history);
      setHasMore(history.length === HISTORY_PAGE_SIZE);
    }
  }, [dateFrom, dateTo, favoritesOnly, heatFilter, history, modelFilter, projectFilter, query]);

  useEffect(() => {
    let active = true;
    const handle = window.setTimeout(() => {
      setLoading(true);
      void onSearch({
        query: query.trim(),
        favoriteOnly: favoritesOnly,
        projectId: projectFilter || null,
        model: modelFilter || null,
        heat: heatFilter || null,
        from: dateFrom || null,
        to: dateTo || null,
        limit: HISTORY_PAGE_SIZE,
        offset: 0,
      })
        .then((rows) => {
          if (active) {
            setRecords(rows);
            setHasMore(hasNextHistoryPage(rows));
            setActionError(null);
          }
        })
        .catch((error: unknown) => {
          if (active) setActionError(error instanceof Error ? error.message : String(error));
        })
        .finally(() => {
          if (active) setLoading(false);
        });
    }, 180);
    return () => {
      active = false;
      window.clearTimeout(handle);
    };
  }, [
    dateFrom,
    dateTo,
    favoritesOnly,
    heatFilter,
    modelFilter,
    onSearch,
    projectFilter,
    query,
  ]);

  const loadMore = async () => {
    if (loadingMore || !hasMore) return;
    setLoadingMore(true);
    try {
      const rows = await onSearch({
        query: query.trim(),
        favoriteOnly: favoritesOnly,
        projectId: projectFilter || null,
        model: modelFilter || null,
        heat: heatFilter || null,
        from: dateFrom || null,
        to: dateTo || null,
        limit: HISTORY_PAGE_SIZE,
        offset: records.length,
      });
      setRecords((current) => appendHistoryPage(current, rows));
      setHasMore(hasNextHistoryPage(rows));
      setActionError(null);
    } catch (error: unknown) {
      setActionError(error instanceof Error ? error.message : String(error));
    } finally {
      setLoadingMore(false);
    }
  };

  const toggleFavorite = async (record: GenerationRecord) => {
    const favorite = await onToggleFavorite(record.id);
    setRecords((current) =>
      favoritesOnly
        ? current.filter((item) => item.id !== record.id)
        : current.map((item) => (item.id === record.id ? { ...item, favorite } : item)),
    );
  };

  const remove = async (record: GenerationRecord) => {
    if (!window.confirm(t("history.confirmDelete"))) return;
    await onDelete(record.id);
    setRecords((current) => current.filter((item) => item.id !== record.id));
  };

  const openSkill = (record: GenerationRecord) => {
    setSkillRecord(record);
    setRecipeName(record.originalRequest.slice(0, 40));
    setRecipeDescription("");
    setRecipeTriggers(record.originalRequest.slice(0, 16));
  };

  const saveSkill = async () => {
    if (!skillRecord || !recipeName.trim()) return;
    setSavingSkill(true);
    try {
      await onSaveAsSkill(skillRecord.id, {
        name: recipeName.trim(),
        description: recipeDescription.trim(),
        triggers: recipeTriggers
          .split(/[,，]/)
          .map((item) => item.trim())
          .filter(Boolean),
        scenarios: ["用户模板"],
      });
      setSkillRecord(null);
    } finally {
      setSavingSkill(false);
    }
  };

  const clearFilters = () => {
    setQuery("");
    setFavoritesOnly(false);
    setProjectFilter("");
    setModelFilter("");
    setHeatFilter("");
    setDateFrom("");
    setDateTo("");
  };

  const hasFilters = Boolean(
    query.trim() ||
      favoritesOnly ||
      projectFilter ||
      modelFilter ||
      heatFilter ||
      dateFrom ||
      dateTo,
  );
  const modelOptions = Array.from(
    new Set(
      history
        .map((record) => record.modelLabel)
        .filter((value): value is string => Boolean(value)),
    ),
  ).sort();

  return (
    <div className="view-shell history-view">
      <div className="view-heading">
        <div>
          <div className="eyebrow">LOCAL HISTORY</div>
          <h1>{t("history.title")}</h1>
          <p>{t("history.subtitle")}</p>
        </div>
      </div>

      <div className="history-toolbar panel">
        <div className="history-toolbar-main">
          <div className="search-box grow">
            <Search size={15} />
            <input
              value={query}
              placeholder={t("history.search")}
              onChange={(event) => setQuery(event.target.value)}
            />
          </div>
          <button
            type="button"
            className={`filter-button ${favoritesOnly ? "active" : ""}`}
            onClick={() => setFavoritesOnly((value) => !value)}
          >
            {favoritesOnly ? <Star size={14} fill="currentColor" /> : <Star size={14} />}
            {favoritesOnly ? t("history.favorites") : t("history.all")}
          </button>
          {hasFilters && (
            <button type="button" className="ghost-button" onClick={clearFilters}>
              {t("history.clearFilters")}
            </button>
          )}
          <span className="history-count">{records.length}</span>
        </div>
        <div className="history-advanced-filters">
          <select
            value={projectFilter}
            aria-label={t("history.projectFilter")}
            onChange={(event) => setProjectFilter(event.target.value)}
          >
            <option value="">{t("history.allProjects")}</option>
            {projects.map((project) => (
              <option value={project.id} key={project.id}>
                {project.name}
              </option>
            ))}
          </select>
          <select
            value={modelFilter}
            aria-label={t("history.modelFilter")}
            onChange={(event) => setModelFilter(event.target.value)}
          >
            <option value="">{t("history.allModels")}</option>
            <option value="__offline__">{t("history.modelOffline")}</option>
            {modelOptions.map((model) => (
              <option value={model} key={model}>
                {model}
              </option>
            ))}
          </select>
          <select
            value={heatFilter}
            aria-label={t("history.heatFilter")}
            onChange={(event) =>
              setHeatFilter(event.target.value as "" | HeatLevel)
            }
          >
            <option value="">{t("history.allHeat")}</option>
            <option value="quick">{t("heat.quick.short")}</option>
            <option value="standard">{t("heat.standard.short")}</option>
            <option value="deep">{t("heat.deep.short")}</option>
          </select>
          <label>
            <span>{t("history.fromDate")}</span>
            <input
              type="date"
              value={dateFrom}
              onChange={(event) => setDateFrom(event.target.value)}
            />
          </label>
          <label>
            <span>{t("history.toDate")}</span>
            <input
              type="date"
              value={dateTo}
              onChange={(event) => setDateTo(event.target.value)}
            />
          </label>
        </div>
      </div>

      {actionError && <div className="inline-error">{actionError}</div>}

      {loading && records.length === 0 ? (
        <div className="empty-panel panel">{t("history.loading")}</div>
      ) : records.length === 0 ? (
        <div className="empty-panel panel">
          <Sparkles size={26} />
          <p>
            {hasFilters ? t("history.noResults") : t("history.empty")}
          </p>
          {hasFilters && (
            <button type="button" className="secondary-button" onClick={clearFilters}>
              {t("history.clearFilters")}
            </button>
          )}
        </div>
      ) : (
        <>
          <div className="history-list">
            {records.map((record) => {
              const expanded = expandedId === record.id;
              return (
                <article className="panel history-card" key={record.id}>
                <div className="history-card-main">
                  <button
                    type="button"
                    className="history-favorite"
                    aria-label={record.favorite ? t("history.unfavorite") : t("history.favorite")}
                    onClick={() => void toggleFavorite(record)}
                  >
                    {record.favorite ? (
                      <BookmarkCheck size={18} />
                    ) : (
                      <Bookmark size={18} />
                    )}
                  </button>
                  <div className="history-copy">
                    <button
                      type="button"
                      className="history-title"
                      onClick={() => setExpandedId(expanded ? null : record.id)}
                    >
                      {record.originalRequest}
                    </button>
                    <div className="history-meta">
                      <span>{record.projectName}</span>
                      <span>
                        <Clock3 size={12} />
                        {formatTime(record.createdAt, locale)}
                      </span>
                      <span>{t(`heat.${record.heat}.short`)}</span>
                      <span>
                        {record.modelLabel ?? t("history.modelOffline")}
                      </span>
                      <span>{record.latencyMs} ms</span>
                    </div>
                  </div>
                </div>

                {expanded && (
                  <pre className="history-prompt">{record.promptText}</pre>
                )}

                <footer className="history-actions">
                  <button
                    type="button"
                    className="ghost-button"
                    onClick={() => setExpandedId(expanded ? null : record.id)}
                  >
                    {expanded ? t("editor.collapse") : t("refs.open")}
                  </button>
                  <div className="history-action-group">
                    <button
                      type="button"
                      className="secondary-button compact"
                      onClick={() => onReuse(record)}
                    >
                      <PlusCircle size={13} />
                      {t("history.reuse")}
                    </button>
                    <button
                      type="button"
                      className="secondary-button compact"
                      onClick={() => openSkill(record)}
                    >
                      <Bookmark size={13} />
                      {t("history.saveAsSkill")}
                    </button>
                    <button
                      type="button"
                      className="secondary-button compact"
                      onClick={() => void onExport(record, "markdown")}
                    >
                      <FileText size={13} />
                      {t("history.exportMd")}
                    </button>
                    <button
                      type="button"
                      className="secondary-button compact"
                      onClick={() => void onExport(record, "json")}
                    >
                      <FileJson2 size={13} />
                      {t("history.exportJson")}
                    </button>
                    <button
                      type="button"
                      className="icon-button danger"
                      aria-label={t("history.delete")}
                      onClick={() => void remove(record)}
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                </footer>
                </article>
              );
            })}
          </div>
          {hasMore && !loading && (
            <button
              type="button"
              className="secondary-button history-load-more"
              disabled={loadingMore}
              onClick={() => void loadMore()}
            >
              {loadingMore ? t("history.loadingMore") : t("history.loadMore")}
            </button>
          )}
        </>
      )}

      {skillRecord && (
        <div className="modal-backdrop" role="presentation" onMouseDown={() => setSkillRecord(null)}>
          <section
            className="modal-card"
            role="dialog"
            aria-modal="true"
            aria-labelledby="recipe-title"
            onMouseDown={(event) => event.stopPropagation()}
          >
            <div className="modal-head">
              <div>
                <span className="section-kicker">{t("history.saveAsSkill")}</span>
                <h2 id="recipe-title">{t("history.recipeName")}</h2>
              </div>
              <button type="button" className="ghost-button" onClick={() => setSkillRecord(null)}>
                {t("common.close")}
              </button>
            </div>
            <div className="modal-body form-stack">
              <label className="form-field">
                <span>{t("history.recipeName")}</span>
                <input
                  autoFocus
                  value={recipeName}
                  onChange={(event) => setRecipeName(event.target.value)}
                />
              </label>
              <label className="form-field">
                <span>{t("history.recipeDescription")}</span>
                <textarea
                  rows={3}
                  value={recipeDescription}
                  onChange={(event) => setRecipeDescription(event.target.value)}
                />
              </label>
              <label className="form-field">
                <span>{t("history.recipeTriggers")}</span>
                <input
                  value={recipeTriggers}
                  onChange={(event) => setRecipeTriggers(event.target.value)}
                />
              </label>
              <div className="modal-note">
                <Download size={14} />
                <span>Source: local:{skillRecord.id} · License: UserProvided</span>
              </div>
            </div>
            <div className="modal-actions">
              <button
                type="button"
                className="secondary-button"
                onClick={() => setSkillRecord(null)}
              >
                {t("common.cancel")}
              </button>
              <button
                type="button"
                className="primary-button"
                disabled={savingSkill || !recipeName.trim()}
                onClick={() => void saveSkill()}
              >
                {t("common.confirm")}
              </button>
            </div>
          </section>
        </div>
      )}
    </div>
  );
}

function formatTime(value: string, locale: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

