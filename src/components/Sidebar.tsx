import {
  BookOpenText,
  Boxes,
  Cpu,
  FolderKanban,
  History,
  LayoutDashboard,
  LockKeyhole,
  Settings,
  ShieldCheck,
  Store,
} from "lucide-react";
import type { ComponentType } from "react";
import { useI18n, type MessageKey } from "../i18n";
import type {
  ContextSnapshot,
  ProjectSummary,
  SkillRecord,
  ViewId,
} from "../lib/types";

interface SidebarProps {
  view: ViewId;
  onViewChange: (view: ViewId) => void;
  project: ProjectSummary | null;
  context: ContextSnapshot | null;
  activeSkills: SkillRecord[];
  collapsed: boolean;
  onOpenProject: () => void;
}

const NAV: Array<{ id: ViewId; label: MessageKey; icon: ComponentType<{ size?: number }> }> = [
  { id: "workbench", label: "nav.workbench", icon: LayoutDashboard },
  { id: "context", label: "nav.context", icon: FolderKanban },
  { id: "skills", label: "nav.skills", icon: BookOpenText },
  { id: "market", label: "nav.market", icon: Store },
  { id: "models", label: "nav.models", icon: Cpu },
  { id: "history", label: "nav.history", icon: History },
  { id: "settings", label: "nav.settings", icon: Settings },
];

export function Sidebar({
  view,
  onViewChange,
  project,
  context,
  activeSkills,
  collapsed,
  onOpenProject,
}: SidebarProps) {
  const { t } = useI18n();
  const dirtyCount = context?.card.gitStatus.dirtyFiles.length ?? 0;
  const branch = context?.card.gitStatus.branch || "no git";
  const indexCount = context?.card.scanStats.indexed ?? 0;
  const redactionCount = context?.redactions.length ?? 0;

  return (
    <aside className={`sidebar ${collapsed ? "collapsed" : ""}`}>
      <div className="sidebar-scroll">
        {!collapsed && <div className="section-kicker">{t("project.current")}</div>}
        <button type="button" className="sidebar-project" onClick={onOpenProject}>
          <span className="project-letter">
            {(project?.name ?? "C").slice(0, 1).toUpperCase()}
          </span>
          {!collapsed && (
            <span className="sidebar-project-copy">
              <strong>{project?.name ?? t("project.add")}</strong>
              <span className="mono">
                {project && context
                  ? `${context.card.techStack.framework || context.card.techStack.language} · ${context.card.techStack.packageManager || "local"}`
                  : t("top.offline")}
              </span>
              <small className={project?.exists === false ? "danger" : ""}>
                {project?.exists === false
                  ? t("project.missing")
                  : t("project.dirty", { branch, count: dirtyCount })}
              </small>
            </span>
          )}
          {collapsed && project?.pinned && <span className="pinned-dot" />}
        </button>

        <nav className="sidebar-nav" aria-label="Primary">
          {NAV.map((item) => {
            const Icon = item.icon;
            return (
              <button
                key={item.id}
                type="button"
                className={view === item.id ? "active" : ""}
                onClick={() => onViewChange(item.id)}
                aria-current={view === item.id ? "page" : undefined}
                aria-label={t(item.label)}
              >
                <Icon size={17} />
                {!collapsed && <span>{t(item.label)}</span>}
              </button>
            );
          })}
        </nav>

        {!collapsed && (
          <>
            <div className="sidebar-divider" />
            <div className="section-kicker">{t("skills.current")}</div>
            <div className="active-recipe-list">
              {activeSkills.slice(0, 3).map((skill, index) => (
                <button
                  key={skill.id}
                  type="button"
                  className="active-recipe"
                  onClick={() => onViewChange("skills")}
                >
                  <span className="recipe-index">{String(index + 1).padStart(2, "0")}</span>
                  <span className="recipe-name">{skill.name}</span>
                  <span className="recipe-live" aria-label={t("skills.enabled")} />
                </button>
              ))}
              {!activeSkills.length && (
                <div className="sidebar-empty">{t("skills.disabled")}</div>
              )}
            </div>
          </>
        )}
      </div>

      {!collapsed ? (
        <div className="privacy-card">
          <div className="privacy-card-title">
            <ShieldCheck size={14} />
            <span>{t("privacy.title")}</span>
          </div>
          <p>{t("privacy.fragments", { count: Math.min(6, indexCount) })}</p>
          <p>{t("privacy.redacted", { count: redactionCount })}</p>
          <small>{t("privacy.local")}</small>
        </div>
      ) : (
        <div className="privacy-icon" aria-label={t("privacy.local")}>
          <LockKeyhole size={16} />
        </div>
      )}
      {collapsed && <Boxes size={15} className="sidebar-foot-icon" />}
    </aside>
  );
}

