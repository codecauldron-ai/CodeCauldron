import { useMemo, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  BadgeCheck,
  BookOpenText,
  ExternalLink,
  FileUp,
  Github,
  Search,
  ShieldAlert,
  ToggleLeft,
  ToggleRight,
  Trash2,
} from "lucide-react";
import { useI18n } from "../../i18n";
import { pickFolder } from "../../lib/native-dialog";
import type { SkillRecord } from "../../lib/types";

interface SkillsViewProps {
  skills: SkillRecord[];
  onToggle: (skillId: string, enabled: boolean) => Promise<void>;
  onImport: (
    kind: "folder" | "github",
    value: string,
    revision?: string,
  ) => Promise<SkillRecord>;
  onDelete: (skillId: string) => Promise<void>;
  onMove: (skillId: string, direction: -1 | 1) => Promise<void>;
}

export function SkillsView({
  skills,
  onToggle,
  onImport,
  onDelete,
  onMove,
}: SkillsViewProps) {
  const { t } = useI18n();
  const [query, setQuery] = useState("");
  const [importKind, setImportKind] = useState<"folder" | "github" | null>(null);
  const [importValue, setImportValue] = useState("");
  const [revision, setRevision] = useState("");
  const [importing, setImporting] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return skills;
    return skills.filter((skill) =>
      [skill.name, skill.description, skill.source, ...skill.triggers, ...skill.scenarios]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  }, [skills, query]);

  const toggle = async (skill: SkillRecord) => {
    setBusyId(skill.id);
    try {
      await onToggle(skill.id, !skill.enabled);
    } finally {
      setBusyId(null);
    }
  };

  const submitImport = async () => {
    if (!importKind || !importValue.trim()) return;
    setImporting(true);
    setImportError(null);
    try {
      await onImport(
        importKind,
        importValue.trim(),
        importKind === "github" ? revision.trim() : undefined,
      );
      setImportKind(null);
      setImportValue("");
      setRevision("");
    } catch (error) {
      setImportError(error instanceof Error ? error.message : String(error));
    } finally {
      setImporting(false);
    }
  };

  return (
    <div className="view-shell skills-view">
      <div className="view-heading">
        <div>
          <div className="eyebrow">RECIPES & PROVENANCE</div>
          <h1>{t("skills.title")}</h1>
          <p>{t("skills.subtitle")}</p>
        </div>
        <div className="heading-actions">
          <button
            type="button"
            className="secondary-button"
            onClick={() => {
              setImportKind("folder");
              setImportError(null);
            }}
          >
            <FileUp size={15} />
            {t("skills.importLocal")}
          </button>
          <button
            type="button"
            className="primary-button"
            onClick={() => {
              setImportKind("github");
              setImportError(null);
            }}
          >
            <Github size={15} />
            {t("skills.importGithub")}
          </button>
        </div>
      </div>

      {importKind && (
        <section className="panel import-panel">
          <div className="import-panel-head">
            <div>
              <span className="section-kicker">{t("skills.importHint")}</span>
              <p>{t("skills.noPermission")}</p>
            </div>
            <button
              type="button"
              className="ghost-button"
              onClick={() => {
                setImportKind(null);
                setImportError(null);
              }}
            >
              {t("common.close")}
            </button>
          </div>
          <div className="import-fields">
            <label className="form-field grow">
              <span>
                {importKind === "folder" ? t("skills.importLocal") : t("skills.importGithub")}
              </span>
              <input
                autoFocus
                value={importValue}
                placeholder={
                  importKind === "folder"
                    ? "D:\\skills\\my-recipe"
                    : "https://github.com/owner/repo"
                }
                onChange={(event) => setImportValue(event.target.value)}
              />
            </label>
            {importKind === "folder" && (
              <button
                type="button"
                className="secondary-button import-browse"
                disabled={importing}
                onClick={() =>
                  void pickFolder(t("skills.importLocal")).then((selected) => {
                    if (selected) setImportValue(selected);
                  })
                }
              >
                {t("project.browse")}
              </button>
            )}
            {importKind === "github" && (
              <label className="form-field revision-field">
                <span>{t("skills.revisionLabel")}</span>
                <input
                  value={revision}
                  placeholder={t("skills.revisionPlaceholder")}
                  onChange={(event) => setRevision(event.target.value)}
                />
              </label>
            )}
            <button
              type="button"
              className="primary-button import-submit"
              disabled={importing || !importValue.trim()}
              onClick={() => void submitImport()}
            >
              {importing ? t("common.loading") : t("common.confirm")}
            </button>
          </div>
          {importError && (
            <div className="inline-error">
              <ShieldAlert size={14} />
              <span>{importError}</span>
            </div>
          )}
        </section>
      )}

      <div className="toolbar-row">
        <div className="search-box">
          <Search size={15} />
          <input
            value={query}
            placeholder={`${t("skills.title")} / ${t("skills.source")} / ${t("skills.license")}`}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
        <div className="toolbar-count">
          {skills.filter((skill) => skill.enabled).length} / {skills.length} {t("skills.enabled")}
        </div>
      </div>

      <div className="skill-grid">
        {visible.map((skill) => (
          <article
            key={skill.id}
            className={`panel skill-card ${skill.enabled ? "" : "disabled"}`}
          >
            <header className="skill-card-head">
              <div className="skill-icon">
                <BookOpenText size={18} />
              </div>
              <div className="skill-title">
                <div>
                  <h3>{skill.name}</h3>
                  {skill.builtin ? (
                    <span className="skill-badge builtin">
                      <BadgeCheck size={11} />
                      {t("skills.builtin")}
                    </span>
                  ) : (
                    <span className="skill-badge local">{t("skills.local")}</span>
                  )}
                </div>
                <button
                  type="button"
                  className={`skill-toggle ${skill.enabled ? "on" : ""}`}
                  disabled={busyId === skill.id}
                  aria-label={skill.enabled ? t("skills.enabled") : t("skills.disabled")}
                  onClick={() => void toggle(skill)}
                >
                  {skill.enabled ? <ToggleRight size={28} /> : <ToggleLeft size={28} />}
                </button>
              </div>
            </header>
            <p className="skill-description">{skill.description}</p>
            <div className="skill-trigger-row">
              {skill.triggers.slice(0, 6).map((trigger) => (
                <span key={trigger}>{trigger}</span>
              ))}
            </div>
            <p className="skill-instruction">{skill.instruction}</p>
            <footer className="skill-meta">
              <div>
                <span>{t("skills.source")}</span>
                <strong>{skill.source}</strong>
              </div>
              <div>
                <span>{t("skills.license")}</span>
                <strong>{skill.license}</strong>
              </div>
              <div className="skill-priority">
                <span>{t("skills.priority", { priority: skill.priority })}</span>
                <ExternalLink size={12} />
              </div>
              <div className="skill-card-actions">
                <button
                  type="button"
                  className="icon-button subtle"
                  aria-label={t("skills.moveUp")}
                  disabled={busyId === skill.id || skills[0]?.id === skill.id}
                  onClick={() => {
                    setBusyId(skill.id);
                    void onMove(skill.id, -1).finally(() => setBusyId(null));
                  }}
                >
                  <ArrowUp size={13} />
                </button>
                <button
                  type="button"
                  className="icon-button subtle"
                  aria-label={t("skills.moveDown")}
                  disabled={
                    busyId === skill.id ||
                    skills[skills.length - 1]?.id === skill.id
                  }
                  onClick={() => {
                    setBusyId(skill.id);
                    void onMove(skill.id, 1).finally(() => setBusyId(null));
                  }}
                >
                  <ArrowDown size={13} />
                </button>
                {!skill.builtin && (
                  <button
                    type="button"
                    className="icon-button subtle danger"
                    aria-label={t("skills.delete")}
                    disabled={busyId === skill.id}
                    onClick={() => {
                      if (!window.confirm(t("skills.confirmDelete", { name: skill.name }))) {
                        return;
                      }
                      setBusyId(skill.id);
                      void onDelete(skill.id).finally(() => setBusyId(null));
                    }}
                  >
                    <Trash2 size={13} />
                  </button>
                )}
              </div>
            </footer>
          </article>
        ))}
      </div>
    </div>
  );
}

