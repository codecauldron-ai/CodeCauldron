import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Braces,
  Check,
  FileCode2,
  GitBranch,
  ListChecks,
  RefreshCw,
  Save,
  ShieldCheck,
  Terminal,
} from "lucide-react";
import { useI18n } from "../../i18n";
import type { ContextSnapshot, ProjectContextCard } from "../../lib/types";

interface ContextViewProps {
  context: ContextSnapshot | null;
  refreshing: boolean;
  onRefresh: () => void;
  onSave: (card: ProjectContextCard) => Promise<void>;
}

export function ContextView({ context, refreshing, onRefresh, onSave }: ContextViewProps) {
  const { t } = useI18n();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState<ProjectContextCard | null>(context?.card ?? null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!editing) {
      setDraft(context?.card ?? null);
    }
  }, [context, editing]);

  if (!context || !draft) {
    return (
      <div className="view-shell">
        <div className="view-heading">
          <div>
            <div className="eyebrow">PROJECT CONTEXT</div>
            <h1>{t("context.title")}</h1>
            <p>{t("context.subtitle")}</p>
          </div>
        </div>
        <div className="empty-panel panel">
          <FileCode2 size={28} />
          <p>{t("context.empty")}</p>
        </div>
      </div>
    );
  }

  const card = draft;
  const update = (patch: Partial<ProjectContextCard>) => setDraft({ ...card, ...patch });
  const updateCommand = (key: keyof ProjectContextCard["commands"], value: string) =>
    update({ commands: { ...card.commands, [key]: value } });
  const updateRule = (index: number, summary: string) =>
    update({
      rules: card.rules.map((rule, ruleIndex) =>
        ruleIndex === index ? { ...rule, summary } : rule,
      ),
    });

  const save = async () => {
    setSaving(true);
    try {
      await onSave(card);
      setEditing(false);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="view-shell context-view">
      <div className="view-heading">
        <div>
          <div className="eyebrow">PROJECT CONTEXT</div>
          <h1>{t("context.title")}</h1>
          <p>{t("context.subtitle")}</p>
        </div>
        <div className="heading-actions">
          <button
            type="button"
            className="secondary-button"
            disabled={refreshing || editing}
            onClick={onRefresh}
          >
            <RefreshCw size={15} className={refreshing ? "spin" : ""} />
            {t("context.refresh")}
          </button>
          {editing ? (
            <>
              <button
                type="button"
                className="secondary-button"
                disabled={saving}
                onClick={() => {
                  setDraft(context.card);
                  setEditing(false);
                }}
              >
                {t("context.cancel")}
              </button>
              <button
                type="button"
                className="primary-button"
                disabled={saving}
                onClick={() => void save()}
              >
                <Save size={14} />
                {t("context.save")}
              </button>
            </>
          ) : (
            <button type="button" className="primary-button" onClick={() => setEditing(true)}>
              {t("context.edit")}
            </button>
          )}
        </div>
      </div>

      <div className="context-summary panel">
        <div>
          <span className="section-kicker">{t("context.generation", { generation: card.indexGeneration })}</span>
          <strong className="mono">{card.projectPath}</strong>
        </div>
        <div className="context-stats">
          <Stat label="SEEN" value={card.scanStats.seen} />
          <Stat label="INDEXED" value={card.scanStats.indexed} />
          <Stat label="SKIPPED" value={card.scanStats.skipped} />
          <Stat label="BYTES" value={formatBytes(card.scanStats.bytes)} />
        </div>
        {card.scanStats.truncated && (
          <span className="status-chip danger">{t("context.truncated")}</span>
        )}
      </div>

      {editing && <div className="edit-banner">{t("context.unsaved")}</div>}

      <div className="context-grid">
        <section className="panel context-card">
          <div className="context-card-head">
            <div className="context-icon">
              <Braces size={17} />
            </div>
            <span className="section-kicker">{t("context.stack")}</span>
          </div>
          {editing ? (
            <div className="form-grid two">
              <Field label="Framework">
                <input
                  value={card.techStack.framework}
                  onChange={(event) =>
                    update({ techStack: { ...card.techStack, framework: event.target.value } })
                  }
                />
              </Field>
              <Field label="Language">
                <input
                  value={card.techStack.language}
                  onChange={(event) =>
                    update({ techStack: { ...card.techStack, language: event.target.value } })
                  }
                />
              </Field>
              <Field label="Package manager">
                <input
                  value={card.techStack.packageManager}
                  onChange={(event) =>
                    update({ techStack: { ...card.techStack, packageManager: event.target.value } })
                  }
                />
              </Field>
            </div>
          ) : (
            <>
              <div className="stack-title">
                <strong>{card.techStack.framework || "—"}</strong>
                <span>{card.techStack.language}</span>
              </div>
              <div className="version-chips">
                {Object.entries(card.techStack.versions).map(([name, version]) => (
                  <span key={name} className="version-chip mono">
                    {name} {version}
                  </span>
                ))}
                {card.techStack.packageManager && (
                  <span className="version-chip mono">{card.techStack.packageManager}</span>
                )}
              </div>
            </>
          )}
        </section>

        <section className="panel context-card">
          <div className="context-card-head">
            <div className="context-icon">
              <Terminal size={17} />
            </div>
            <span className="section-kicker">{t("context.commands")}</span>
          </div>
          <div className="command-list">
            {(["install", "dev", "build", "test", "lint"] as const).map((key) => (
              <div className="command-row" key={key}>
                <span>{key}</span>
                {editing ? (
                  <input
                    className="mono"
                    value={card.commands[key]}
                    onChange={(event) => updateCommand(key, event.target.value)}
                  />
                ) : (
                  <code>{card.commands[key] || "—"}</code>
                )}
              </div>
            ))}
          </div>
        </section>

        <section className="panel context-card wide">
          <div className="context-card-head">
            <div className="context-icon">
              <ListChecks size={17} />
            </div>
            <span className="section-kicker">{t("context.rules")}</span>
          </div>
          <div className="rule-list">
            {card.rules.map((rule, index) => (
              <div className="rule-row" key={rule.file}>
                <code>{rule.file}</code>
                {editing ? (
                  <textarea
                    rows={3}
                    value={rule.summary}
                    onChange={(event) => updateRule(index, event.target.value)}
                  />
                ) : (
                  <p>{rule.summary}</p>
                )}
              </div>
            ))}
            {!card.rules.length && <div className="muted-line">—</div>}
          </div>
        </section>

        <section className="panel context-card">
          <div className="context-card-head">
            <div className="context-icon">
              <GitBranch size={17} />
            </div>
            <span className="section-kicker">{t("context.git")}</span>
          </div>
          <div className="git-summary">
            <div className="git-branch">
              <code>{card.gitStatus.branch || "no git"}</code>
              <span>{card.gitStatus.dirtyFiles.length} dirty</span>
            </div>
            <div className="commit-list">
              {card.gitStatus.recentCommits.slice(0, 4).map((commit) => (
                <div key={commit.hash}>
                  <code>{commit.hash}</code>
                  <span>{commit.summary}</span>
                </div>
              ))}
            </div>
            {card.gitStatus.dirtyFiles.length > 0 && (
              <div className="dirty-files mono">
                {card.gitStatus.dirtyFiles.slice(0, 8).map((file) => (
                  <span key={file}>{file}</span>
                ))}
              </div>
            )}
          </div>
        </section>

        <section className="panel context-card">
          <div className="context-card-head">
            <div className="context-icon">
              <FileCode2 size={17} />
            </div>
            <span className="section-kicker">{t("context.files")}</span>
          </div>
          <div className="file-chip-list">
            {card.keyFiles.slice(0, 12).map((file) => (
              <span className="file-chip mono" key={file}>
                {file}
              </span>
            ))}
          </div>
        </section>

        <section className="panel context-card">
          <div className="context-card-head">
            <div className="context-icon">
              <Braces size={17} />
            </div>
            <span className="section-kicker">{t("context.symbols")}</span>
          </div>
          <div className="symbol-table">
            {card.symbols.slice(0, 10).map((symbol) => (
              <div key={`${symbol.file}:${symbol.line}:${symbol.name}`}>
                <span className={`symbol-kind ${symbol.kind}`}>{symbol.kind}</span>
                <code>{symbol.name}</code>
                <small className="mono">
                  {symbol.file}:{symbol.line}
                </small>
              </div>
            ))}
          </div>
        </section>

        <section className="panel context-card">
          <div className="context-card-head">
            <div className="context-icon">
              <FileCode2 size={17} />
            </div>
            <span className="section-kicker">{t("context.digest")}</span>
          </div>
          {editing ? (
            <textarea
              rows={7}
              className="mono"
              value={card.directoryDigest}
              onChange={(event) => update({ directoryDigest: event.target.value })}
            />
          ) : (
            <pre className="digest-block">{card.directoryDigest}</pre>
          )}
        </section>

        <section className="panel context-card wide">
          <div className="context-card-head">
            <div className="context-icon">
              <ShieldCheck size={17} />
            </div>
            <span className="section-kicker">{t("context.redactions")}</span>
            <span className="accent-count">{context.redactions.length}</span>
          </div>
          {context.redactions.length ? (
            <div className="redaction-list">
              {context.redactions.map((notice, index) => (
                <div className="redaction-row" key={`${notice.relativePath}:${notice.line}:${index}`}>
                  <code>{notice.relativePath}</code>
                  <span>{notice.kind}</span>
                  <span className="mono">{notice.line || "file"}</span>
                  <span className="placeholder-chip">{notice.placeholder}</span>
                </div>
              ))}
            </div>
          ) : (
            <div className="muted-line">{t("context.noRedactions")}</div>
          )}
        </section>
      </div>

      <section className="panel issues-panel">
        <div className="context-card-head">
          <div className="context-icon">
            {card.issues.length ? <AlertTriangle size={17} /> : <Check size={17} />}
          </div>
          <span className="section-kicker">{t("context.issues")}</span>
        </div>
        {card.issues.length ? (
          <div className="issue-list">
            {card.issues.map((issue, index) => (
              <div key={`${issue.code}:${index}`}>
                <code>{issue.code}</code>
                <span>{issue.message}</span>
              </div>
            ))}
          </div>
        ) : (
          <div className="muted-line">{t("context.noIssues")}</div>
        )}
      </section>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: string | number }) {
  return (
    <div>
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="form-field">
      <span>{label}</span>
      {children}
    </label>
  );
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MiB`;
}

