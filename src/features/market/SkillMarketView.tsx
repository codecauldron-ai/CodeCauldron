import {
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type FormEvent,
} from "react";
import {
  AlertTriangle,
  Check,
  CloudOff,
  Copy,
  Download,
  ExternalLink,
  GitFork,
  RefreshCw,
  Search,
  Star,
  Store,
  X,
} from "lucide-react";
import { useI18n } from "../../i18n";
import { isTransientMarketFailure } from "../../lib/market";
import type {
  MarketPayload,
  MarketSkill,
  SkillImportStage,
  SkillRecord,
} from "../../lib/types";
import {
  finishSkillImport,
  getSkillImportSnapshot,
  skillImportKey,
  startSkillImport,
  subscribeSkillImports,
  updateSkillImportStage,
} from "./skillImportGate";

interface SkillMarketViewProps {
  onLoad: (refresh: boolean) => Promise<MarketPayload>;
  onSearch: (query: string, refresh: boolean) => Promise<MarketPayload>;
  onOpenUrl: (url: string) => Promise<void>;
  onImport: (
    url: string,
    onProgress?: (stage: SkillImportStage) => void,
  ) => Promise<SkillRecord>;
  onCopy: (text: string) => Promise<boolean>;
}

function errorText(error: unknown, fallback: string): string {
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message?: unknown }).message;
    const recovery = (error as { recovery?: unknown }).recovery;
    if (typeof message === "string" && message.trim()) {
      return typeof recovery === "string" && recovery.trim()
        ? `${message.trim()} ${recovery.trim()}`
        : message.trim();
    }
  }
  if (error instanceof Error && error.message.trim()) return error.message;
  if (typeof error === "string" && error.trim()) return error;
  return fallback;
}

export function SkillMarketView({
  onLoad,
  onSearch,
  onOpenUrl,
  onImport,
  onCopy,
}: SkillMarketViewProps) {
  const { t, locale } = useI18n();
  const [payload, setPayload] = useState<MarketPayload | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [activeQuery, setActiveQuery] = useState("");
  const [category, setCategory] = useState("all");
  const [visibleCount, setVisibleCount] = useState(24);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [notice, setNotice] = useState<{
    kind: "ok" | "error" | "soft";
    text: string;
  } | null>(null);
  const [syncing, setSyncing] = useState(false);
  const requestSeq = useRef(0);
  const activeQueryRef = useRef("");
  const syncingRef = useRef(false);
  const importState = useSyncExternalStore(
    subscribeSkillImports,
    getSkillImportSnapshot,
    getSkillImportSnapshot,
  );
  const busyItems = importState.active;

  const syncFromNetwork = async (manual = false) => {
    if (syncingRef.current) return;
    syncingRef.current = true;
    setSyncing(true);
    try {
      const next = await onLoad(true);
      if (activeQueryRef.current !== "") return;
      setPayload(next);
      setCategory((current) =>
        current === "all" || next.categories.some((item) => item.key === current && item.count > 0)
          ? current
          : "all",
      );
      if (manual) {
        if (next.warnings.length > 0) {
          const warning = next.warnings[0];
          setNotice(
            isTransientMarketFailure(warning)
              ? {
                  kind: "soft",
                  text: t("market.serviceBusy", { count: next.items.length }),
                }
              : { kind: "error", text: warning },
          );
        } else {
          setNotice({ kind: "ok", text: t("market.refreshed") });
        }
      }
    } catch (syncError) {
      if (manual) {
        const message = errorText(syncError, t("market.loadFailed"));
        const localCount = payload?.items.length ?? 0;
        setNotice(
          isTransientMarketFailure(message) && localCount > 0
            ? {
                kind: "soft",
                text: t("market.serviceBusy", { count: localCount }),
              }
            : { kind: "error", text: message },
        );
      }
    } finally {
      syncingRef.current = false;
      setSyncing(false);
    }
  };

  const load = async (searchQuery = activeQuery) => {
    const seq = ++requestSeq.current;
    activeQueryRef.current = searchQuery;
    setLoading(true);
    setError(null);
    try {
      const next = searchQuery ? await onSearch(searchQuery, false) : await onLoad(false);
      if (seq !== requestSeq.current) return;
      setPayload(next);
      setCategory((current) =>
        current === "all" || next.categories.some((item) => item.key === current && item.count > 0)
          ? current
          : "all",
      );
      if (!searchQuery && (next.stale || next.items.length === 0)) void syncFromNetwork(false);
    } catch (loadError) {
      if (seq !== requestSeq.current) return;
      setError(errorText(loadError, t("market.loadFailed")));
    } finally {
      if (seq === requestSeq.current) setLoading(false);
    }
  };

  useEffect(() => {
    void load("");
  }, []);

  const submitSearch = (event: FormEvent) => {
    event.preventDefault();
    const next = query.trim();
    setCategory("all");
    setVisibleCount(24);
    setNotice(null);
    setActiveQuery(next);
    void load(next);
  };

  const clearSearch = () => {
    setQuery("");
    setActiveQuery("");
    setCategory("all");
    setVisibleCount(24);
    setNotice(null);
    void load("");
  };

  const sorted = useMemo(() => {
    if (!payload) return [] as MarketSkill[];
    return [...payload.items].sort((left, right) => right.stars - left.stars);
  }, [payload]);

  const filtered = useMemo(
    () => (category === "all" ? sorted : sorted.filter((item) => item.category === category)),
    [category, sorted],
  );

  const visible = filtered.slice(0, visibleCount);

  const openRepo = async (item: MarketSkill) => {
    try {
      await onOpenUrl(item.url);
    } catch (openError) {
      setNotice({ kind: "error", text: errorText(openError, t("market.openFailed")) });
    }
  };

  const copyUrl = async (item: MarketSkill) => {
    const ok = await onCopy(item.url);
    if (ok) {
      setCopiedId(item.id);
      window.setTimeout(() => setCopiedId((current) => (current === item.id ? null : current)), 1500);
    }
  };

  const importSkill = async (item: MarketSkill) => {
    const key = skillImportKey(item.url);
    const token = startSkillImport(key);
    if (token === null) return;
    try {
      const skill = await onImport(item.url, (stage) => {
        updateSkillImportStage(key, token, stage);
      });
      finishSkillImport(key, token, {
        kind: "ok",
        text: t("market.imported", { name: skill.name }),
      });
    } catch (importError) {
      finishSkillImport(key, token, {
        kind: "error",
        text: errorText(importError, t("market.importFailed")),
      });
    }
  };

  const importStageText = (stage: SkillImportStage) => {
    switch (stage) {
      case "downloading":
        return t("market.importStageDownloading");
      case "validating":
        return t("market.importStageValidating");
      case "extracting":
        return t("market.importStageExtracting");
      case "importing":
        return t("market.importStageImporting");
    }
  };

  return (
    <div className="view-shell market-view">
      <div className="view-heading">
        <div>
          <div className="eyebrow">SKILL MARKET</div>
          <h1>{t("market.title")}</h1>
          <p>{t("market.subtitle")}</p>
        </div>
        <div className="heading-actions">
          <button
            type="button"
            className="secondary-button"
            disabled={syncing}
            onClick={() => void syncFromNetwork(true)}
          >
            <RefreshCw size={15} className={syncing ? "spin" : undefined} />
            {t("market.refresh")}
          </button>
        </div>
      </div>

      <form className="market-search panel" onSubmit={submitSearch}>
        <Search size={16} aria-hidden="true" />
        <input
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder={t("market.searchPlaceholder")}
          aria-label={t("market.searchPlaceholder")}
          maxLength={96}
        />
        {activeQuery && (
          <button
            type="button"
            className="icon-button"
            aria-label={t("market.clear")}
            title={t("market.clear")}
            onClick={clearSearch}
          >
            <X size={15} />
          </button>
        )}
        <button type="submit" className="primary-button" disabled={loading || !query.trim()}>
          {t("market.search")}
        </button>
      </form>

      {notice && (
        <div className={`market-notice ${notice.kind}`} role="status">
          {notice.kind === "error" ? (
            <AlertTriangle size={14} />
          ) : notice.kind === "soft" ? (
            <CloudOff size={14} />
          ) : (
            <Check size={14} />
          )}
          <span>{notice.text}</span>
          {notice.kind === "soft" && (
            <button
              type="button"
              className="market-notice-action"
              disabled={syncing}
              onClick={() => {
                setNotice(null);
                void syncFromNetwork(true);
              }}
            >
              {t("market.retry")}
            </button>
          )}
        </div>
      )}

      {loading && !payload && (
        <div className="panel market-state" role="status">
          <span className="spinner" aria-hidden="true" />
          <span>{t("market.loading")}</span>
        </div>
      )}

      {error && !payload && (
        <div className="panel market-state error" role="alert">
          <AlertTriangle size={16} />
          <span>{error}</span>
          <button type="button" className="secondary-button" onClick={() => void load("")}>
            {t("market.retry")}
          </button>
        </div>
      )}

      {payload && (
        <>
          <div className="market-summary">
            <span className="market-summary-main">
              <Store size={14} aria-hidden="true" />
              {activeQuery
                ? t("market.searchSummary", { query: activeQuery, count: filtered.length })
                : t("market.summary", { count: payload.items.length })}
            </span>
            <span className="market-summary-meta">
              {syncing ? t("market.syncing") : t("market.rankedByStars")}
              {" · "}
              {payload.fetchedAt
                ? new Date(payload.fetchedAt).toLocaleString(locale, {
                    month: "2-digit",
                    day: "2-digit",
                    hour: "2-digit",
                    minute: "2-digit",
                  })
                : ""}
            </span>
          </div>

          <div className="market-categories" role="tablist" aria-label={t("market.categories")}>
            <button
              type="button"
              role="tab"
              aria-selected={category === "all"}
              className={`market-chip ${category === "all" ? "active" : ""}`}
              onClick={() => {
                setCategory("all");
                setVisibleCount(24);
              }}
            >
              {t("market.all")}
              <span>{payload.items.length}</span>
            </button>
            {payload.categories
              .filter((item) => item.count > 0)
              .map((item) => (
                <button
                  type="button"
                  role="tab"
                  aria-selected={category === item.key}
                  key={item.key}
                  className={`market-chip ${category === item.key ? "active" : ""}`}
                  onClick={() => {
                    setCategory(item.key);
                    setVisibleCount(24);
                  }}
                >
                  {locale === "zh-CN" ? item.labelZh : item.labelEn}
                  <span>{item.count}</span>
                </button>
              ))}
          </div>

          {error && (
            <div className="market-notice error" role="alert">
              <AlertTriangle size={14} />
              <span>{error}</span>
            </div>
          )}

          {visible.length === 0 && !loading ? (
            <div className="panel market-state">
              <span>{t("market.empty")}</span>
            </div>
          ) : (
            <div className={`market-list ${loading ? "loading" : ""}`}>
              {visible.map((item, index) => {
                const key = skillImportKey(item.url);
                const stage = busyItems[key];
                const importNotice = importState.notifications[key];
                return (
                  <article className="market-card panel" key={item.id}>
                  <div className="market-rank">{String(index + 1).padStart(2, "0")}</div>
                  <div className="market-card-body">
                    <div className="market-card-head">
                      <button
                        type="button"
                        className="market-repo"
                        onClick={() => void openRepo(item)}
                        title={t("market.open")}
                      >
                        {item.repo}
                      </button>
                      <div className="market-card-stats">
                        <span className="market-stat star" title={t("market.stars")}>
                          <Star size={13} aria-hidden="true" />
                          {item.stars.toLocaleString(locale)}
                        </span>
                        <span className="market-stat" title={t("market.forks")}>
                          <GitFork size={13} aria-hidden="true" />
                          {item.forks.toLocaleString(locale)}
                        </span>
                      </div>
                    </div>
                    <div className="market-tags">
                      <span className="market-tag category">
                        {locale === "zh-CN" ? item.categoryZh : item.categoryEn}
                      </span>
                      <span className={`market-tag ${item.access === "mixed" ? "mixed" : "free"}`}>
                        {item.access === "mixed" ? t("market.accessMixed") : t("market.accessFree")}
                      </span>
                      {item.language && <span className="market-tag ghost">{item.language}</span>}
                      {item.license && <span className="market-tag ghost">{item.license}</span>}
                      {item.updatedAt && (
                        <span className="market-tag ghost">{item.updatedAt.slice(0, 10)}</span>
                      )}
                    </div>
                    <p className="market-desc-zh" lang="zh-CN">
                      {item.descriptionZh}
                    </p>
                    <p className="market-desc-en" lang="en">
                      {item.descriptionEn}
                    </p>
                    {item.topics.length > 0 && (
                      <div className="market-topics">
                        {item.topics.slice(0, 6).map((topic) => (
                          <span key={topic}>#{topic}</span>
                        ))}
                      </div>
                    )}
                    {importNotice && (
                      <div
                        className={`market-notice ${importNotice.kind}`}
                        role="status"
                      >
                        {importNotice.kind === "error" ? (
                          <AlertTriangle size={14} />
                        ) : (
                          <Check size={14} />
                        )}
                        <span>{importNotice.text}</span>
                      </div>
                    )}
                  </div>
                  <div className="market-card-actions">
                    <button
                      type="button"
                      className="secondary-button"
                      onClick={() => void openRepo(item)}
                    >
                      <ExternalLink size={14} />
                      {t("market.open")}
                    </button>
                    <button
                      type="button"
                      className="primary-button"
                      disabled={stage !== undefined}
                      onClick={() => void importSkill(item)}
                    >
                      <Download size={14} />
                      {stage ? importStageText(stage) : t("market.import")}
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={t("market.copyUrl")}
                      title={t("market.copyUrl")}
                      onClick={() => void copyUrl(item)}
                    >
                      {copiedId === item.id ? <Check size={15} /> : <Copy size={15} />}
                    </button>
                  </div>
                </article>
                );
              })}
            </div>
          )}

          {filtered.length > visibleCount && (
            <div className="market-more">
              <button
                type="button"
                className="secondary-button"
                onClick={() => setVisibleCount((count) => count + 24)}
              >
                {t("market.loadMore", { count: filtered.length - visibleCount })}
              </button>
            </div>
          )}
        </>
      )}
    </div>
  );
}
