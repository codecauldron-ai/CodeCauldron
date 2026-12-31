import { useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  CheckCircle2,
  Flame,
  FolderOpen,
  Laptop,
  Radar,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { useI18n } from "../../i18n";
import { pickFolder } from "../../lib/native-dialog";
import type {
  ContextSnapshot,
  OllamaDetection,
  ProjectSummary,
} from "../../lib/types";

interface OnboardingProps {
  browserMode: boolean;
  project: ProjectSummary | null;
  context: ContextSnapshot | null;
  onChooseProject: (path: string) => Promise<void>;
  onUseDemo: () => Promise<void>;
  onDetectOllama: () => Promise<OllamaDetection>;
  onUseOllama: (model: string) => Promise<void>;
  onGenerateFirst: (request: string) => Promise<boolean>;
  onFinish: () => void;
}

export function Onboarding({
  browserMode,
  project,
  context,
  onChooseProject,
  onUseDemo,
  onDetectOllama,
  onUseOllama,
  onGenerateFirst,
  onFinish,
}: OnboardingProps) {
  const { t } = useI18n();
  const [step, setStep] = useState(1);
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [detection, setDetection] = useState<OllamaDetection | null>(null);
  const [request, setRequest] = useState("美化登录页");
  const [generated, setGenerated] = useState(false);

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

  const chooseDemo = () =>
    run(async () => {
      await onUseDemo();
      setStep(2);
    });

  const choosePath = () =>
    run(async () => {
      if (!path.trim()) throw new Error(t("error.invalidPath"));
      await onChooseProject(path.trim());
      setStep(2);
    });

  const detect = () =>
    run(async () => {
      const result = await onDetectOllama();
      setDetection(result);
    });

  const useOllama = (model: string) =>
    run(async () => {
      await onUseOllama(model);
      setStep(3);
    });

  const firstGenerate = () =>
    run(async () => {
      const ok = await onGenerateFirst(request.trim());
      if (ok) setGenerated(true);
    });

  return (
    <div className="onboarding-shell">
      <div className="onboarding-glow" aria-hidden="true" />
      <header className="onboarding-top">
        <div className="brand-lockup">
          <div className="brand-mark">
            <span>&lt;/&gt;</span>
          </div>
          <div>
            <strong>{t("brand.name")}</strong>
            <span>{t("brand.tagline")}</span>
          </div>
        </div>
        <div className="onboarding-step-pill">{t("onboarding.step", { current: step })}</div>
      </header>

      <main className="onboarding-main">
        <aside className="onboarding-aside">
          <div className="eyebrow">CODECAULDRON · LOCAL FIRST</div>
          <h1>{t("onboarding.title")}</h1>
          <div className="onboarding-steps">
            {[1, 2, 3].map((item) => (
              <div key={item} className={`${step === item ? "active" : ""} ${step > item ? "done" : ""}`}>
                <span>{step > item ? <Check size={14} /> : item}</span>
                <div>
                  <strong>
                    {item === 1
                      ? t("onboarding.step1")
                      : item === 2
                        ? t("onboarding.step2")
                        : t("onboarding.step3")}
                  </strong>
                  <p>
                    {item === 1
                      ? t("onboarding.step1Body")
                      : item === 2
                        ? t("onboarding.step2Body")
                        : t("onboarding.step3Body")}
                  </p>
                </div>
              </div>
            ))}
          </div>
          <div className="onboarding-safety">
            <ShieldCheck size={15} />
            <span>{t("settings.privacyBody")}</span>
          </div>
        </aside>

        <section className="onboarding-card panel">
          {step === 1 && (
            <div className="onboarding-step-content">
              <div className="onboarding-icon">
                <FolderOpen size={23} />
              </div>
              <span className="section-kicker">STEP 01 · PROJECT</span>
              <h2>{t("onboarding.step1")}</h2>
              <p>{t("onboarding.step1Body")}</p>
              {browserMode && (
                <div className="demo-callout">
                  <Sparkles size={17} />
                  <div>
                    <strong>{t("onboarding.useDemo")}</strong>
                    <p>{t("onboarding.demoHint")}</p>
                  </div>
                  <button
                    type="button"
                    className="primary-button"
                    disabled={busy}
                    onClick={() => void chooseDemo()}
                  >
                    {t("onboarding.useDemo")}
                    <ArrowRight size={15} />
                  </button>
                </div>
              )}
              <div className="divider-label"><span>or</span></div>
              <label className="form-field">
                <span>{t("onboarding.chooseFolder")}</span>
                <div className="path-input-row">
                  <input
                    className="mono"
                    value={path}
                    placeholder="D:\\work\\your-project"
                    onChange={(event) => setPath(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") void choosePath();
                    }}
                  />
                  <button
                    type="button"
                    className="secondary-button"
                    disabled={busy}
                    onClick={() =>
                      void run(async () => {
                        const selected = await pickFolder(t("onboarding.chooseFolder"));
                        if (selected) setPath(selected);
                      })
                    }
                  >
                    <FolderOpen size={14} />
                    {t("project.browse")}
                  </button>
                  <button
                    type="button"
                    className="secondary-button"
                    disabled={busy || !path.trim()}
                    onClick={() => void choosePath()}
                  >
                    {t("onboarding.next")}
                    <ArrowRight size={14} />
                  </button>
                </div>
              </label>
              {error && <div className="inline-error">{error}</div>}
            </div>
          )}

          {step === 2 && (
            <div className="onboarding-step-content">
              <div className="onboarding-icon">
                <Laptop size={23} />
              </div>
              <span className="section-kicker">STEP 02 · MODEL</span>
              <h2>{t("onboarding.step2")}</h2>
              <p>{t("onboarding.step2Body")}</p>
              <div className="project-confirm-chip">
                <CheckCircle2 size={15} />
                <span>
                  {project?.name} · {context?.card.techStack.framework} · {context?.card.scanStats.indexed} files
                </span>
              </div>
              <button
                type="button"
                className="ollama-detect-card"
                disabled={busy}
                onClick={() => void detect()}
              >
                <span className="ollama-radar"><Radar size={20} /></span>
                <span>
                  <strong>{t("models.detectOllama")}</strong>
                  <small>{t("models.subtitle")}</small>
                </span>
                <ArrowRight size={16} />
              </button>
              {detection && (
                <div className="ollama-result">
                  {!detection.available ? (
                    <p>{t("models.ollamaMissing")}</p>
                  ) : detection.models.length === 0 ? (
                    <p>{t("models.ollamaNoModels")}</p>
                  ) : (
                    <>
                      <p>{t("models.ollamaRunning", { count: detection.models.length })}</p>
                      <div className="ollama-models">
                        {detection.models.map((model) => (
                          <button
                            type="button"
                            key={model}
                            className="secondary-button"
                            disabled={busy}
                            onClick={() => void useOllama(model)}
                          >
                            <CheckCircle2 size={14} />
                            {model}
                          </button>
                        ))}
                      </div>
                    </>
                  )}
                </div>
              )}
              {error && <div className="inline-error">{error}</div>}
              <div className="onboarding-actions">
                <button type="button" className="ghost-button" onClick={() => setStep(1)}>
                  <ArrowLeft size={14} />
                  {t("onboarding.back")}
                </button>
                <button
                  type="button"
                  className="secondary-button"
                  disabled={busy}
                  onClick={() => setStep(3)}
                >
                  {t("onboarding.skip")}
                  <ArrowRight size={14} />
                </button>
              </div>
            </div>
          )}

          {step === 3 && (
            <div className="onboarding-step-content">
              <div className="onboarding-icon">
                <Flame size={23} />
              </div>
              <span className="section-kicker">STEP 03 · FIRST FORGE</span>
              <h2>{t("onboarding.step3")}</h2>
              <p>{t("onboarding.step3Body")}</p>
              <label className="form-field">
                <span>{t("onboarding.requestLabel")}</span>
                <textarea
                  rows={2}
                  value={request}
                  placeholder={t("request.placeholder")}
                  onChange={(event) => {
                    setRequest(event.target.value);
                    setGenerated(false);
                  }}
                />
              </label>
              {generated && (
                <div className="ready-box onboarding-ready">
                  <CheckCircle2 size={15} />
                  <span>{t("onboarding.ready")}</span>
                </div>
              )}
              {error && <div className="inline-error">{error}</div>}
              <div className="onboarding-actions">
                <button type="button" className="ghost-button" onClick={() => setStep(2)}>
                  <ArrowLeft size={14} />
                  {t("onboarding.back")}
                </button>
                <div className="onboarding-action-group">
                  <button
                    type="button"
                    className="secondary-button"
                    disabled={busy || !request.trim()}
                    onClick={() => void firstGenerate()}
                  >
                    <Sparkles size={14} />
                    {t("onboarding.generate")}
                  </button>
                  <button
                    type="button"
                    className="primary-button"
                    disabled={!generated}
                    onClick={onFinish}
                  >
                    {t("onboarding.finish")}
                    <ArrowRight size={14} />
                  </button>
                </div>
              </div>
            </div>
          )}
        </section>
      </main>
    </div>
  );
}

