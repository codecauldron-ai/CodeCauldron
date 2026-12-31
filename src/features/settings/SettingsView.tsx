import { useEffect, useState } from "react";
import {
  Database,
  Globe2,
  Info,
  Keyboard,
  Save,
  ShieldCheck,
  Terminal,
  Trash2,
} from "lucide-react";
import { useI18n } from "../../i18n";
import type { AppSettings, Locale, ShortcutMap } from "../../lib/types";

interface SettingsViewProps {
  settings: AppSettings;
  projectCount: number;
  onChangeLocale: (locale: Locale) => void;
  onSave: (settings: AppSettings) => Promise<void>;
  onClearData: () => Promise<void>;
}

const SHORTCUT_FIELDS: Array<{ key: keyof ShortcutMap; label: string }> = [
  { key: "summon", label: "settings.shortcut.summon" },
  { key: "quick", label: "settings.shortcut.quick" },
  { key: "standard", label: "settings.shortcut.standard" },
  { key: "deep", label: "settings.shortcut.deep" },
  { key: "copy", label: "settings.shortcut.copy" },
  { key: "inject", label: "settings.shortcut.inject" },
  { key: "close", label: "settings.shortcut.close" },
];

export function SettingsView({
  settings,
  projectCount,
  onChangeLocale,
  onSave,
  onClearData,
}: SettingsViewProps) {
  const { t, locale } = useI18n();
  const [shortcuts, setShortcuts] = useState(settings.shortcuts);
  const [topK, setTopK] = useState(settings.topK);
  const [agentCommand, setAgentCommand] = useState(settings.agentCommand ?? "");
  const [saving, setSaving] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  useEffect(() => {
    setShortcuts(settings.shortcuts);
    setTopK(settings.topK);
    setAgentCommand(settings.agentCommand ?? "");
  }, [settings]);

  const save = async () => {
    setSaving(true);
    setSaveError(null);
    try {
      await onSave({
        ...settings,
        shortcuts,
        topK,
        agentCommand: agentCommand.trim() || null,
      });
    } catch (error) {
      setSaveError(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };

  const clearData = async () => {
    if (!window.confirm(t("settings.clearConfirm"))) return;
    setClearing(true);
    try {
      await onClearData();
    } finally {
      setClearing(false);
    }
  };

  const dirty =
    JSON.stringify(shortcuts) !== JSON.stringify(settings.shortcuts) ||
    topK !== settings.topK ||
    (agentCommand.trim() || null) !== (settings.agentCommand ?? null);

  return (
    <div className="view-shell settings-view">
      <div className="view-heading">
        <div>
          <div className="eyebrow">PREFERENCES</div>
          <h1>{t("settings.title")}</h1>
          <p>{t("settings.subtitle")}</p>
        </div>
        <div className="heading-actions">
          <button
            type="button"
            className="primary-button"
            disabled={!dirty || saving}
            onClick={() => void save()}
          >
            <Save size={14} />
            {t("context.save")}
          </button>
        </div>
      </div>

      <div className="settings-grid">
        {saveError && (
          <div className="inline-error settings-error" role="alert">
            {saveError}
          </div>
        )}
        <section className="panel settings-card">
          <div className="settings-card-head">
            <div className="context-icon">
              <Globe2 size={17} />
            </div>
            <div>
              <h2>{t("settings.language")}</h2>
              <p>{t("settings.languageNote")}</p>
            </div>
          </div>
          <div className="language-options">
            <button
              type="button"
              className={locale === "zh-CN" ? "active" : ""}
              onClick={() => onChangeLocale("zh-CN")}
            >
              <strong>简体中文</strong>
              <span>zh-CN · 默认</span>
            </button>
            <button
              type="button"
              className={locale === "en-US" ? "active" : ""}
              onClick={() => onChangeLocale("en-US")}
            >
              <strong>English</strong>
              <span>en-US</span>
            </button>
          </div>
        </section>

        <section className="panel settings-card">
          <div className="settings-card-head">
            <div className="context-icon">
              <ShieldCheck size={17} />
            </div>
            <div>
              <h2>{t("settings.privacy")}</h2>
              <p>{t("settings.privacyBody")}</p>
            </div>
          </div>
          <div className="privacy-facts">
            <div>
              <span>API Keys</span>
              <strong>OS keyring only</strong>
            </div>
            <div>
              <span>Telemetry</span>
              <strong>None</strong>
            </div>
            <div>
              <span>Model redirects</span>
              <strong>Rejected</strong>
            </div>
            <div>
              <span>Agent commands</span>
              <strong>Explicit confirmation</strong>
            </div>
          </div>
        </section>

        <section className="panel settings-card wide">
          <div className="settings-card-head">
            <div className="context-icon">
              <Keyboard size={17} />
            </div>
            <div>
              <h2>{t("settings.shortcuts")}</h2>
              <p>{t("settings.shortcutNote")}</p>
            </div>
          </div>
          <div className="shortcut-grid">
            {SHORTCUT_FIELDS.map((field) => (
              <label className="shortcut-field" key={field.key}>
                <span>{t(field.label as never)}</span>
                <input
                  className="mono"
                  value={shortcuts[field.key]}
                  onChange={(event) =>
                    setShortcuts({ ...shortcuts, [field.key]: event.target.value })
                  }
                />
              </label>
            ))}
            <label className="shortcut-field">
              <span>Top-K retrieval</span>
              <input
                type="number"
                min={1}
                max={100}
                value={topK}
                onChange={(event) => setTopK(Math.max(1, Math.min(100, Number(event.target.value) || 8)))}
              />
            </label>
          </div>
          {dirty && <div className="edit-banner">{t("context.unsaved")}</div>}
        </section>

        <section className="panel settings-card wide">
          <div className="settings-card-head">
            <div className="context-icon">
              <Terminal size={17} />
            </div>
            <div>
              <h2>{t("settings.agentTitle")}</h2>
              <p>{t("settings.agentBody")}</p>
            </div>
          </div>
          <label className="shortcut-field agent-command-field">
            <span>{t("settings.agentCommand")}</span>
            <input
              className="mono"
              value={agentCommand}
              placeholder={t("settings.agentPlaceholder")}
              spellCheck={false}
              onChange={(event) => setAgentCommand(event.target.value)}
            />
          </label>
          <p className="settings-muted">{t("settings.agentHint")}</p>
        </section>

        <section className="panel settings-card">
          <div className="settings-card-head">
            <div className="context-icon">
              <Database size={17} />
            </div>
            <div>
              <h2>{t("settings.privacy")}</h2>
              <p>{t("settings.clearConfirm")}</p>
            </div>
          </div>
          <button
            type="button"
            className="danger-button"
            disabled={clearing}
            onClick={() => void clearData()}
          >
            <Trash2 size={14} />
            {t("settings.clearData")}
          </button>
          <p className="settings-muted">{projectCount} projects stored locally</p>
        </section>

        <section className="panel settings-card">
          <div className="settings-card-head">
            <div className="context-icon">
              <Info size={17} />
            </div>
            <div>
              <h2>{t("settings.about")}</h2>
              <p>{t("settings.version")}</p>
            </div>
          </div>
          <p className="about-spec">{t("settings.spec")}</p>
          <div className="about-links">
            <span>Local-first</span>
            <span>No relay server</span>
            <span>No account</span>
          </div>
        </section>
      </div>
    </div>
  );
}

