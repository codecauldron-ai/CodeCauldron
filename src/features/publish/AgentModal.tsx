import { AlertTriangle, CheckCircle2, Play, Square, X, XCircle } from "lucide-react";
import { useI18n } from "../../i18n";
import type { AgentFinished, AgentPreview } from "../../lib/types";

interface AgentModalProps {
  preview: AgentPreview | null;
  error: string | null;
  running: boolean;
  cancelling: boolean;
  finished: AgentFinished | null;
  liveOutput: string;
  onConfirm: () => void;
  onCancel: () => void;
  onClose: () => void;
}

export function AgentModal({
  preview,
  error,
  running,
  cancelling,
  finished,
  liveOutput,
  onConfirm,
  onCancel,
  onClose,
}: AgentModalProps) {
  const { t } = useI18n();
  const canClose = !running;

  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onMouseDown={() => {
        if (canClose) onClose();
      }}
    >
      <section
        className="modal-card agent-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="agent-modal-title"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="modal-head">
          <div>
            <span className="section-kicker">LOCAL AGENT · EXPLICIT CONFIRMATION</span>
            <h2 id="agent-modal-title">{t("publish.agentTitle")}</h2>
          </div>
          <button
            type="button"
            className="icon-button"
            aria-label={t("common.close")}
            disabled={!canClose}
            onClick={onClose}
          >
            <X size={18} />
          </button>
        </div>
        <div className="modal-body">
          <p>{t("publish.agentBody")}</p>
          {error && (
            <div className="inline-error">
              <AlertTriangle size={15} />
              <span>{error}</span>
            </div>
          )}
          {preview && !finished && (
            <div className="agent-preview">
              <div>
                <span>EXECUTABLE</span>
                <code>{preview.executable}</code>
              </div>
              <div>
                <span>ARGS</span>
                <code>{JSON.stringify(preview.args)}</code>
              </div>
              <div>
                <span>CWD</span>
                <code>{preview.cwd}</code>
              </div>
              <div className="agent-command-line">
                <span>COMMAND</span>
                <pre>{preview.display}</pre>
              </div>
              <div className="agent-digest">
                <span>DIGEST</span>
                <code>{preview.digest}</code>
              </div>
            </div>
          )}
          {(running || finished) && (liveOutput || finished?.output) && (
            <div className="agent-result">
              {finished && (
                <div
                  className={
                    finished.cancelled
                      ? "ready-box"
                      : finished.exitCode === 0
                        ? "ready-box"
                        : "inline-error"
                  }
                >
                  {finished.cancelled ? (
                    <Square size={14} />
                  ) : finished.exitCode === 0 ? (
                    <CheckCircle2 size={15} />
                  ) : (
                    <XCircle size={15} />
                  )}
                  <span>
                    {finished.cancelled
                      ? `${t("publish.agentCancelled")} · ${finished.durationMs} ms`
                      : `exit ${finished.exitCode} · ${finished.durationMs} ms`}
                  </span>
                </div>
              )}
              <pre>{liveOutput || finished?.output || "(no output)"}</pre>
            </div>
          )}
          {finished && !liveOutput && !finished.output && (
            <div className="agent-result">
              <div className={finished.exitCode === 0 ? "ready-box" : "inline-error"}>
                {finished.exitCode === 0 ? <CheckCircle2 size={15} /> : <XCircle size={15} />}
                <span>
                  exit {finished.exitCode} · {finished.durationMs} ms
                </span>
              </div>
              <pre>{finished.output || "(no output)"}</pre>
            </div>
          )}
          {running && (
            <div className="agent-running">
              <span className="spinner" />
              <span>
                {cancelling ? t("publish.agentStopping") : t("publish.agentStreaming")}
              </span>
            </div>
          )}
        </div>
        <div className="modal-actions">
          {running ? (
            <button
              type="button"
              className="secondary-button danger"
              disabled={cancelling}
              onClick={onCancel}
            >
              <Square size={13} />
              {cancelling ? t("publish.agentStopping") : t("publish.agentStop")}
            </button>
          ) : (
            <button type="button" className="secondary-button" onClick={onClose}>
              {finished ? t("common.close") : t("publish.agentCancel")}
            </button>
          )}
          {preview && !finished && !running && (
            <button
              type="button"
              className="primary-button"
              onClick={onConfirm}
            >
              <Play size={14} />
              {t("publish.agentRun")}
            </button>
          )}
        </div>
      </section>
    </div>
  );
}

