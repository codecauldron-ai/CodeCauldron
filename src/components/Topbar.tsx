import {
  Check,
  CircleAlert,
  FolderOpen,
  Globe2,
  PanelLeftClose,
  PanelLeftOpen,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { ContextSnapshot, ProjectSummary, ProviderConfig } from "../lib/types";
import { OrbSphere } from "./OrbSphere";

interface TopbarProps {
  project: ProjectSummary | null;
  context: ContextSnapshot | null;
  providers: ProviderConfig[];
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
  onOpenProject: () => void;
  onOpenOrb: () => void;
}

export function Topbar({
  project,
  context,
  providers,
  sidebarCollapsed,
  onToggleSidebar,
  onOpenProject,
  onOpenOrb,
}: TopbarProps) {
  const { t, locale, setLocale } = useI18n();
  const hasModel = providers.some((provider) => provider.enabled);
  const stack = context
    ? [context.card.techStack.framework, context.card.techStack.language].filter(Boolean).join(" · ")
    : "";

  return (
    <header className="topbar">
      <div className="topbar-brand">
        <button
          type="button"
          className="icon-button desktop-only"
          aria-label={sidebarCollapsed ? t("nav.expand") : t("nav.collapse")}
          onClick={onToggleSidebar}
        >
          {sidebarCollapsed ? <PanelLeftOpen size={17} /> : <PanelLeftClose size={17} />}
        </button>
        <div className="brand-mark" aria-hidden="true">
          <span>&lt;/&gt;</span>
        </div>
        <div className="brand-copy">
          <strong>{t("brand.name")}</strong>
          <span>{t("brand.tagline")}</span>
        </div>
      </div>

      <button type="button" className="project-strip" onClick={onOpenProject}>
        {project?.exists ? (
          <CircleAlert size={13} className="project-dot ok" />
        ) : (
          <CircleAlert size={13} className="project-dot warn" />
        )}
        <FolderOpen size={14} />
        <span className="mono project-strip-path">
          {project?.canonicalPath ?? t("project.change")}
        </span>
        {stack && <span className="project-strip-stack">{stack}</span>}
      </button>

      {context && (
        <div className="indexed-pill">
          <Check size={12} />
          <span>{t("top.indexed", { count: context.card.scanStats.indexed })}</span>
        </div>
      )}

      <div className="topbar-actions">
        <button
          type="button"
          className="orb-launcher"
          aria-label={t("top.openOrb")}
          title={t("top.openOrb")}
          onClick={onOpenOrb}
        >
          <OrbSphere size="mini" />
          <span>{t("top.orb")}</span>
        </button>
        <div className={`mode-pill ${hasModel ? "ready" : ""}`}>
          <span className="mode-dot" />
          {hasModel ? t("top.modelReady") : t("top.offline")}
        </div>
        <button
          type="button"
          className="language-button"
          aria-label={t("top.switchLanguage")}
          onClick={() => setLocale(locale === "zh-CN" ? "en-US" : "zh-CN")}
        >
          <Globe2 size={14} />
          <span>{t("common.languageShort")}</span>
        </button>
        <div className="avatar" aria-hidden="true">
          CC
        </div>
      </div>
    </header>
  );
}

