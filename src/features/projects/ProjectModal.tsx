import { useState } from "react";
import {
  Check,
  FolderOpen,
  MapPin,
  Pin,
  Radar,
  Trash2,
  X,
} from "lucide-react";
import { useI18n } from "../../i18n";
import { pickFolder } from "../../lib/native-dialog";
import type {
  ForegroundProjectDetection,
  ProjectSummary,
} from "../../lib/types";

interface ProjectModalProps {
  projects: ProjectSummary[];
  activeProjectId?: string | null;
  onClose: () => void;
  onSelect: (project: ProjectSummary) => Promise<void>;
  onRegister: (path: string) => Promise<void>;
  onPin: (project: ProjectSummary, pinned: boolean) => Promise<void>;
  onRemove: (project: ProjectSummary) => Promise<void>;
  onDetect: () => Promise<ForegroundProjectDetection>;
}

export function ProjectModal({
  projects,
  activeProjectId,
  onClose,
  onSelect,
  onRegister,
  onPin,
  onRemove,
  onDetect,
}: ProjectModalProps) {
  const { t } = useI18n();
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [candidate, setCandidate] = useState<ForegroundProjectDetection | null>(null);

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
    } finally {
      setBusy(false);
    }
  };

  const register = () =>
    run(async () => {
      if (!path.trim()) throw new Error(t("error.invalidPath"));
      await onRegister(path.trim());
      setPath("");
      onClose();
    });

  const detect = () =>
    run(async () => {
      const result = await onDetect();
      setCandidate(result);
    });

  const detectedProject = candidate?.projectId
    ? projects.find((project) => project.id === candidate.projectId) ?? null
    : null;

  return (
    <div className="modal-backdrop" role="presentation" onMouseDown={onClose}>
      <section
        className="modal-card project-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="project-modal-title"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="modal-head">
          <div>
            <span className="section-kicker">LOCAL PROJECTS · MAX 10</span>
            <h2 id="project-modal-title">{t("project.recent")}</h2>
          </div>
          <button type="button" className="icon-button" aria-label={t("common.close")} onClick={onClose}>
            <X size={18} />
          </button>
        </div>

        <div className="modal-body">
          <div className="project-register-row">
            <div className="search-box grow">
              <FolderOpen size={15} />
              <input
                className="mono"
                value={path}
                placeholder={t("project.path")}
                onChange={(event) => setPath(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && path.trim()) void register();
                }}
              />
            </div>
            <button
              type="button"
              className="secondary-button"
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  const selected = await pickFolder(t("project.browse"));
                  if (selected) setPath(selected);
                })
              }
            >
              <FolderOpen size={14} />
              {t("project.browse")}
            </button>
            <button
              type="button"
              className="primary-button"
              disabled={busy || !path.trim()}
              onClick={() => void register()}
            >
              {t("project.register")}
            </button>
            <button
              type="button"
              className="secondary-button"
              disabled={busy}
              onClick={() => void detect()}
            >
              <Radar size={14} />
              {t("project.change")}
            </button>
          </div>

          {candidate && (
            <div className={`detected-banner ${detectedProject ? "" : "muted"}`}>
              <div>
                <strong>
                  {detectedProject
                    ? t("project.detected")
                    : t("project.notDetected")}
                </strong>
                <span>
                  {candidate.processName ?? "Unknown"} · {candidate.title ?? candidate.reason}
                </span>
              </div>
              {detectedProject && (
                <button
                  type="button"
                  className="secondary-button compact"
                  disabled={busy}
                  onClick={() =>
                    void run(async () => {
                      await onSelect(detectedProject);
                      onClose();
                    })
                  }
                >
                  <Check size={13} />
                  {t("common.confirm")}
                </button>
              )}
            </div>
          )}

          {error && <div className="inline-error">{error}</div>}

          <div className="project-list">
            {projects.map((project) => (
              <article
                className={`project-row ${project.id === activeProjectId ? "active" : ""}`}
                key={project.id}
              >
                <button
                  type="button"
                  className="project-row-main"
                  disabled={busy}
                  onClick={() =>
                    void run(async () => {
                      await onSelect(project);
                      onClose();
                    })
                  }
                >
                  <span className="project-row-icon">
                    {project.pinned ? <Pin size={15} /> : <FolderOpen size={15} />}
                  </span>
                  <span className="project-row-copy">
                    <strong>
                      {project.name}
                      {project.pinned && <em>{t("project.pinned")}</em>}
                    </strong>
                    <code>{project.canonicalPath}</code>
                    {!project.exists && <small>{t("project.missing")}</small>}
                  </span>
                  {project.id === activeProjectId && <Check size={15} />}
                </button>
                <div className="project-row-actions">
                  <button
                    type="button"
                    className="icon-button subtle"
                    aria-label={project.pinned ? t("project.unpin") : t("project.pin")}
                    disabled={busy}
                    onClick={() => void run(() => onPin(project, !project.pinned))}
                  >
                    {project.pinned ? <MapPin size={15} /> : <Pin size={15} />}
                  </button>
                  <button
                    type="button"
                    className="icon-button danger"
                    aria-label={t("project.remove")}
                    disabled={busy}
                    onClick={() => void run(() => onRemove(project))}
                  >
                    <Trash2 size={15} />
                  </button>
                </div>
              </article>
            ))}
            {!projects.length && (
              <div className="empty-panel compact">
                <FolderOpen size={22} />
                <p>{t("project.notDetected")}</p>
              </div>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}

