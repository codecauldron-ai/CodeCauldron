import { useEffect, useMemo, useRef, useState } from "react";
import {
  CheckCircle2,
  CircleDollarSign,
  CloudCog,
  Cpu,
  KeyRound,
  Laptop,
  Plus,
  Radar,
  RefreshCw,
  Save,
  ServerCog,
  Trash2,
  XCircle,
} from "lucide-react";
import { useI18n } from "../../i18n";
import type {
  OllamaDetection,
  ProviderConfig,
  ProviderTestResult,
  RemoteModel,
  UsageBucket,
} from "../../lib/types";

type ProviderKind = ProviderConfig["kind"];
const MAGPIE_BASE_URL = "http://127.0.0.1:3425/v1";

interface ModelsViewProps {
  providers: ProviderConfig[];
  onSave: (provider: ProviderConfig, apiKey?: string) => Promise<ProviderConfig>;
  onDelete: (providerId: string) => Promise<void>;
  onDetectOllama: () => Promise<OllamaDetection>;
  onListModels: (kind: string, baseUrl: string, apiKey?: string) => Promise<RemoteModel[]>;
  onTest: (providerId: string) => Promise<ProviderTestResult>;
  loadUsage: (groupBy: "day" | "model") => Promise<UsageBucket[]>;
}

interface Preset {
  kind: ProviderKind;
  preset?: "openai" | "deepseek" | "custom" | null;
  label: string;
  displayName: string;
  baseUrl: string;
  modelName: string;
  key: string;
  icon: typeof CloudCog;
}

const PRESETS: Preset[] = [
  {
    kind: "openai_compatible",
    preset: "openai",
    label: "models.openaiPreset",
    displayName: "OpenAI",
    baseUrl: "https://api.openai.com/v1",
    modelName: "gpt-5-mini",
    key: "models.openaiPreset",
    icon: CloudCog,
  },
  {
    kind: "openai_compatible",
    preset: "deepseek",
    label: "models.deepseekPreset",
    displayName: "DeepSeek",
    baseUrl: "https://api.deepseek.com",
    modelName: "deepseek-chat",
    key: "models.deepseekPreset",
    icon: ServerCog,
  },
  {
    kind: "anthropic",
    label: "models.anthropicPreset",
    displayName: "Claude",
    baseUrl: "https://api.anthropic.com",
    modelName: "claude-sonnet-4-5",
    key: "models.anthropicPreset",
    icon: Cpu,
  },
  {
    kind: "gemini",
    label: "models.geminiPreset",
    displayName: "Gemini",
    baseUrl: "https://generativelanguage.googleapis.com",
    modelName: "gemini-2.5-flash",
    key: "models.geminiPreset",
    icon: Radar,
  },
  {
    kind: "openai_compatible",
    preset: "custom",
    label: "models.magpiePreset",
    displayName: "Magpie",
    baseUrl: MAGPIE_BASE_URL,
    modelName: "",
    key: "models.magpiePreset",
    icon: ServerCog,
  },
  {
    kind: "ollama",
    label: "models.ollamaPreset",
    displayName: "Ollama",
    baseUrl: "http://127.0.0.1:11434",
    modelName: "",
    key: "models.ollamaPreset",
    icon: Laptop,
  },
];

function isLocalGatewayUrl(raw: string): boolean {
  try {
    const url = new URL(raw);
    return (
      url.protocol === "http:" &&
      (url.hostname === "127.0.0.1" ||
        url.hostname === "localhost" ||
        url.hostname === "::1" ||
        url.hostname === "[::1]")
    );
  } catch {
    return false;
  }
}

function isMagpieBaseUrl(raw: string): boolean {
  return raw.replace(/\/+$/, "").toLowerCase() === MAGPIE_BASE_URL;
}

function makeBlank(kind: ProviderKind = "openai_compatible"): ProviderConfig {
  return {
    id: "",
    kind,
    preset: null,
    displayName: "",
    baseUrl: kind === "ollama" ? "http://127.0.0.1:11434" : "https://",
    modelName: "",
    keyringAccount: null,
    enabled: true,
    priority: 100,
    timeoutMs: 30_000,
    maxRetries: 2,
    inputCostPerMillion: null,
    outputCostPerMillion: null,
    currency: "USD",
    createdAt: "",
    hasKey: false,
  };
}

export function ModelsView({
  providers,
  onSave,
  onDelete,
  onDetectOllama,
  onListModels,
  onTest,
  loadUsage,
}: ModelsViewProps) {
  const { t } = useI18n();
  const [form, setForm] = useState<ProviderConfig | null>(null);
  const [apiKey, setApiKey] = useState("");
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [detecting, setDetecting] = useState(false);
  const [detection, setDetection] = useState<OllamaDetection | null>(null);
  const [magpieModels, setMagpieModels] = useState<RemoteModel[]>([]);
  const [magpieSelection, setMagpieSelection] = useState("");
  const [magpieProbeTick, setMagpieProbeTick] = useState(0);
  const [probingMagpie, setProbingMagpie] = useState(false);
  const [savingMagpie, setSavingMagpie] = useState(false);
  const [gatewayNotice, setGatewayNotice] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);
  const [remoteModels, setRemoteModels] = useState<RemoteModel[]>([]);
  const [listingModels, setListingModels] = useState(false);
  const [testingId, setTestingId] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<Record<string, ProviderTestResult>>({});
  const [usageGroup, setUsageGroup] = useState<"day" | "model">("day");
  const [usage, setUsage] = useState<UsageBucket[]>([]);
  const [usageLoading, setUsageLoading] = useState(false);
  const magpieProbeInFlight = useRef(false);

  useEffect(() => {
    let active = true;
    setUsageLoading(true);
    void loadUsage(usageGroup)
      .then((rows) => {
        if (active) setUsage(rows);
      })
      .finally(() => {
        if (active) setUsageLoading(false);
      });
    return () => {
      active = false;
    };
  }, [loadUsage, providers.length, usageGroup]);

  useEffect(() => {
    let active = true;
    const probeMagpie = async () => {
      if (magpieProbeInFlight.current) return;
      magpieProbeInFlight.current = true;
      setProbingMagpie(true);
      try {
        const models = await onListModels("openai_compatible", MAGPIE_BASE_URL);
        if (!active) return;
        setMagpieModels(models);
        if (models.length > 0) {
          setGatewayNotice((current) => (current?.kind === "error" ? null : current));
        }
      } catch {
        if (active) setMagpieModels([]);
      } finally {
        magpieProbeInFlight.current = false;
        if (active) setProbingMagpie(false);
      }
    };
    void probeMagpie();
    const timer = window.setInterval(() => void probeMagpie(), 15_000);
    window.addEventListener("focus", probeMagpie);
    return () => {
      active = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", probeMagpie);
    };
  }, [magpieProbeTick, onListModels]);

  const configuredMagpie = useMemo(
    () =>
      providers.find(
        (provider) =>
          provider.kind === "openai_compatible" &&
          provider.enabled &&
          isMagpieBaseUrl(provider.baseUrl),
      ),
    [providers],
  );

  useEffect(() => {
    const configuredModel = configuredMagpie?.modelName ?? "";
    if (configuredModel && magpieModels.some((model) => model.id === configuredModel)) {
      setMagpieSelection(configuredModel);
      return;
    }
    setMagpieSelection("");
  }, [configuredMagpie?.modelName, magpieModels]);

  const connectedCount = useMemo(
    () => providers.filter((provider) => provider.enabled).length,
    [providers],
  );

  const startPreset = (preset: Preset) => {
    const next = makeBlank(preset.kind);
    next.preset = preset.preset ?? null;
    next.displayName = preset.displayName;
    next.baseUrl = preset.baseUrl;
    next.modelName = preset.modelName;
    next.id = `provider-${crypto.randomUUID?.() ?? Date.now()}`;
    setForm(next);
    setRemoteModels([]);
    setApiKey("");
    setFormError(null);
  };

  const editProvider = (provider: ProviderConfig) => {
    setForm({ ...provider });
    setRemoteModels([]);
    setApiKey("");
    setFormError(null);
  };

  const save = async () => {
    if (!form) return;
    if (!form.displayName.trim() || !form.baseUrl.trim() || !form.modelName.trim()) {
      setFormError("Display name, Base URL, and model name are required.");
      return;
    }
    setSaving(true);
    setFormError(null);
    try {
      await onSave({ ...form, id: form.id || `provider-${Date.now()}` }, apiKey);
      setForm(null);
      setApiKey("");
    } catch (error) {
      setFormError(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };

  const detect = async () => {
    setDetecting(true);
    try {
      setDetection(await onDetectOllama());
    } finally {
      setDetecting(false);
    }
  };

  const useOllama = async (modelName: string) => {
    await onSave(
      {
        ...makeBlank("ollama"),
        id: `provider-${crypto.randomUUID?.() ?? Date.now()}`,
        displayName: "Ollama",
        baseUrl: "http://127.0.0.1:11434",
        modelName,
        priority: providers.length * 10 + 10,
      },
      undefined,
    );
  };

  const fetchModels = async () => {
    if (!form || form.kind !== "openai_compatible") return;
    if (!form.baseUrl.trim()) {
      setFormError(t("models.baseUrlRequired"));
      return;
    }
    setListingModels(true);
    setFormError(null);
    try {
      const models = await onListModels(
        form.kind,
        form.baseUrl.trim(),
        apiKey.trim() || undefined,
      );
      setRemoteModels(models);
      if (models.length === 0) setFormError(t("models.modelsEmpty"));
    } catch (error) {
      setRemoteModels([]);
      setFormError(error instanceof Error ? error.message : String(error));
    } finally {
      setListingModels(false);
    }
  };

  const applyRemoteModel = (modelId: string) => {
    const model = remoteModels.find((item) => item.id === modelId);
    if (!model) return;
    setForm((current) => {
      if (!current) return current;
      const label = model.displayName.trim() || model.id;
      const localMagpie = /(?:127\.0\.0\.1|localhost):3425/.test(current.baseUrl);
      const automaticName =
        current.displayName.trim() === "" ||
        current.displayName === "Magpie" ||
        current.displayName === "OpenAI";
      return {
        ...current,
        modelName: model.id,
        displayName: automaticName
          ? localMagpie
            ? `Magpie · ${label}`
            : label
          : current.displayName,
        inputCostPerMillion: model.inputCostPerMillion ?? null,
        outputCostPerMillion: model.outputCostPerMillion ?? null,
        currency: model.currency ?? current.currency ?? "USD",
      };
    });
  };

  const useMagpieModel = async (modelId: string) => {
    const model = magpieModels.find((item) => item.id === modelId);
    if (!model) return;
    const previousSelection = configuredMagpie?.modelName ?? "";
    setMagpieSelection(modelId);
    setSavingMagpie(true);
    setGatewayNotice(null);
    const existing = providers.find(
      (provider) =>
        provider.kind === "openai_compatible" &&
        isMagpieBaseUrl(provider.baseUrl),
    );
    try {
      await onSave(
        {
          ...makeBlank("openai_compatible"),
          id: existing?.id ?? `provider-${crypto.randomUUID?.() ?? Date.now()}`,
          preset: "custom",
          displayName: `Magpie · ${model.displayName.trim() || model.id}`,
          baseUrl: MAGPIE_BASE_URL,
          modelName: model.id,
          keyringAccount: existing?.keyringAccount ?? null,
          priority: existing?.priority ?? 0,
          timeoutMs: existing?.timeoutMs ?? 60_000,
          maxRetries: existing?.maxRetries ?? 1,
          inputCostPerMillion: model.inputCostPerMillion ?? null,
          outputCostPerMillion: model.outputCostPerMillion ?? null,
          currency: model.currency ?? "USD",
          createdAt: existing?.createdAt ?? "",
          hasKey: existing?.hasKey ?? false,
        },
        undefined,
      );
      setGatewayNotice({ kind: "ok", text: t("models.magpieSaved") });
    } catch (error) {
      setMagpieSelection(previousSelection);
      setGatewayNotice({
        kind: "error",
        text: error instanceof Error ? error.message : String(error),
      });
    } finally {
      setSavingMagpie(false);
    }
  };

  const test = async (providerId: string) => {
    setTestingId(providerId);
    try {
      const result = await onTest(providerId);
      setTestResults((current) => ({ ...current, [providerId]: result }));
    } finally {
      setTestingId(null);
    }
  };

  return (
    <div className="view-shell models-view">
      <div className="view-heading">
        <div>
          <div className="eyebrow">LOCAL GATEWAY</div>
          <h1>{t("models.title")}</h1>
          <p>{t("models.subtitle")}</p>
        </div>
        <div className="heading-actions">
          <button
            type="button"
            className="secondary-button"
            disabled={detecting}
            onClick={() => void detect()}
          >
            <Radar size={15} className={detecting ? "spin" : ""} />
            {detecting ? t("models.detecting") : t("models.detectOllama")}
          </button>
          <button
            type="button"
            className="primary-button"
            onClick={() => {
              setForm(makeBlank());
              setRemoteModels([]);
              setApiKey("");
              setFormError(null);
            }}
          >
            <Plus size={15} />
            {t("models.add")}
          </button>
        </div>
      </div>

      {magpieModels.length > 0 && (
        <section className="panel ollama-panel magpie-panel">
          <div className="context-card-head">
            <div className="context-icon">
              <ServerCog size={17} />
            </div>
            <span className="section-kicker">MAGPIE · 127.0.0.1:3425</span>
          </div>
          <div className="gateway-picker-row">
            <span>{t("models.magpieFound", { count: magpieModels.length })}</span>
            <div className="gateway-select-wrap">
              <select
                aria-label={t("models.magpieChoose")}
                value={magpieSelection}
                disabled={savingMagpie}
                onChange={(event) => {
                  if (event.target.value) void useMagpieModel(event.target.value);
                }}
              >
                <option value="" disabled>
                  {t("models.magpieChoose")}
                </option>
                {magpieModels.map((model) => (
                  <option key={model.id} value={model.id}>
                    {model.displayName === model.id
                      ? model.id
                      : `${model.displayName} · ${model.id}`}
                  </option>
                ))}
              </select>
              <button
                type="button"
                className="icon-button"
                aria-label={t("models.magpieRefresh")}
                title={t("models.magpieRefresh")}
                disabled={probingMagpie}
                onClick={() => setMagpieProbeTick((tick) => tick + 1)}
              >
                <RefreshCw size={15} className={probingMagpie ? "spin" : ""} />
              </button>
            </div>
          </div>
          {gatewayNotice && (
            <div className={gatewayNotice.kind === "ok" ? "inline-ok" : "inline-error"}>
              {gatewayNotice.text}
            </div>
          )}
        </section>
      )}

      {detection && (
        <section className="panel ollama-panel">
          <div className="context-card-head">
            <div className="context-icon">
              <Laptop size={17} />
            </div>
            <span className="section-kicker">OLLAMA · 127.0.0.1:11434</span>
          </div>
          {!detection.available ? (
            <p>{detection.message === "no_models" ? t("models.ollamaNoModels") : t("models.ollamaMissing")}</p>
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
                    onClick={() => void useOllama(model)}
                  >
                    <CheckCircle2 size={14} />
                    {t("models.useOllama")} · <span className="mono">{model}</span>
                  </button>
                ))}
              </div>
            </>
          )}
        </section>
      )}

      {form && (
        <section className="panel provider-form">
          <div className="provider-form-head">
            <div>
              <span className="section-kicker">{t("models.add")}</span>
              <p>{t("models.offlineNote")}</p>
            </div>
            <button
              type="button"
              className="icon-button"
              onClick={() => {
                setForm(null);
                setRemoteModels([]);
              }}
            >
              <XCircle size={18} />
            </button>
          </div>
          <div className="form-grid three">
            <label className="form-field">
              <span>{t("models.type")}</span>
              <select
                value={form.kind}
                onChange={(event) => {
                  const kind = event.target.value as ProviderKind;
                  setForm({
                    ...form,
                    kind,
                    preset: null,
                    baseUrl:
                      kind === "ollama"
                        ? "http://127.0.0.1:11434"
                        : form.kind === "ollama"
                          ? "https://"
                          : form.baseUrl,
                  });
                  setRemoteModels([]);
                }}
              >
                <option value="openai_compatible">{t("models.openaiPreset")}</option>
                <option value="anthropic">{t("models.anthropicPreset")}</option>
                <option value="gemini">{t("models.geminiPreset")}</option>
                <option value="ollama">{t("models.ollamaPreset")}</option>
              </select>
            </label>
            <label className="form-field">
              <span>{t("models.name")}</span>
              <input
                value={form.displayName}
                onChange={(event) => setForm({ ...form, displayName: event.target.value })}
              />
            </label>
            <div className="form-field">
              <span>{t("models.model")}</span>
              <div className="model-input-row">
                <input
                  value={form.modelName}
                  onChange={(event) => setForm({ ...form, modelName: event.target.value })}
                />
                {form.kind === "openai_compatible" && (
                  <button
                    type="button"
                    className="secondary-button"
                    disabled={listingModels || !form.baseUrl.trim()}
                    onClick={() => void fetchModels()}
                  >
                    <RefreshCw size={14} className={listingModels ? "spin" : ""} />
                    {listingModels ? t("models.loadingModels") : t("models.fetchModels")}
                  </button>
                )}
              </div>
            </div>
            <label className="form-field span-two">
              <span>{t("models.baseUrl")}</span>
              <input
                className="mono"
                value={form.baseUrl}
                onChange={(event) => setForm({ ...form, baseUrl: event.target.value })}
              />
            </label>
            {form.kind !== "ollama" && (
              <label className="form-field">
                <span>{t("models.key")}</span>
                <div className="key-input-wrap">
                  <KeyRound size={14} />
                  <input
                    type="password"
                    autoComplete="off"
                    value={apiKey}
                    placeholder={
                      form.hasKey
                        ? t("models.keyStored")
                        : form.kind === "openai_compatible" &&
                            isLocalGatewayUrl(form.baseUrl)
                          ? t("models.keyOptional")
                          : t("models.keyPlaceholder")
                    }
                    onChange={(event) => setApiKey(event.target.value)}
                  />
                </div>
              </label>
            )}
            {remoteModels.length > 0 && (
              <label className="form-field span-three">
                <span>{t("models.chooseModel", { count: remoteModels.length })}</span>
                <select
                  value={
                    remoteModels.some((model) => model.id === form.modelName)
                      ? form.modelName
                      : ""
                  }
                  onChange={(event) => applyRemoteModel(event.target.value)}
                >
                  <option value="" disabled>
                    {t("models.chooseModel", { count: remoteModels.length })}
                  </option>
                  {remoteModels.map((model) => (
                    <option key={model.id} value={model.id}>
                      {model.displayName === model.id
                        ? model.id
                        : `${model.displayName} · ${model.id}`}
                    </option>
                  ))}
                </select>
              </label>
            )}
            <label className="form-field">
              <span>{t("models.inputCost")}</span>
              <input
                type="number"
                min="0"
                step="0.01"
                value={form.inputCostPerMillion ?? ""}
                onChange={(event) =>
                  setForm({
                    ...form,
                    inputCostPerMillion: event.target.value === "" ? null : Number(event.target.value),
                  })
                }
              />
            </label>
            <label className="form-field">
              <span>{t("models.outputCost")}</span>
              <input
                type="number"
                min="0"
                step="0.01"
                value={form.outputCostPerMillion ?? ""}
                onChange={(event) =>
                  setForm({
                    ...form,
                    outputCostPerMillion: event.target.value === "" ? null : Number(event.target.value),
                  })
                }
              />
            </label>
            <label className="form-field">
              <span>{t("models.currency")}</span>
              <select
                value={form.currency ?? "USD"}
                onChange={(event) =>
                  setForm({ ...form, currency: event.target.value as "USD" | "CNY" })
                }
              >
                <option value="USD">USD</option>
                <option value="CNY">CNY</option>
              </select>
            </label>
          </div>
          {formError && <div className="inline-error">{formError}</div>}
          <div className="form-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => {
                setForm(null);
                setRemoteModels([]);
              }}
            >
              {t("common.cancel")}
            </button>
            <button
              type="button"
              className="primary-button"
              disabled={saving}
              onClick={() => void save()}
            >
              <Save size={14} />
              {t("models.save")}
            </button>
          </div>
        </section>
      )}

      {providers.length === 0 && !form ? (
        <section className="empty-panel panel">
          <Cpu size={25} />
          <p>{t("models.noProviders")}</p>
          <div className="preset-grid">
            {PRESETS.map((preset) => {
              const Icon = preset.icon;
              return (
                <button
                  type="button"
                  className="preset-card"
                  key={`${preset.kind}-${preset.preset ?? "default"}`}
                  onClick={() => startPreset(preset)}
                >
                  <Icon size={17} />
                  <span>{t(preset.key as never)}</span>
                </button>
              );
            })}
          </div>
        </section>
      ) : (
        <div className="provider-list">
          {providers.map((provider) => {
            const result = testResults[provider.id];
            return (
              <article className="panel provider-card" key={provider.id}>
                <div className="provider-icon">
                  {provider.kind === "ollama" ? <Laptop size={19} /> : <CloudCog size={19} />}
                </div>
                <div className="provider-main">
                  <div className="provider-title-row">
                    <h3>{provider.displayName}</h3>
                    <span className="provider-kind">{provider.kind.replace("_", " ")}</span>
                    {provider.enabled && <span className="status-chip ok">{t("skills.enabled")}</span>}
                  </div>
                  <div className="provider-model mono">{provider.modelName}</div>
                  <div className="provider-url mono">{provider.baseUrl}</div>
                  <div className="provider-key">
                    <KeyRound size={12} />
                    {provider.kind === "ollama" ||
                    (provider.kind === "openai_compatible" &&
                      isLocalGatewayUrl(provider.baseUrl))
                      ? "local · no key"
                      : provider.hasKey
                        ? t("models.keyStored")
                        : t("models.keyMissing")}
                  </div>
                  {result && (
                    <div className={`provider-test ${result.ok ? "ok" : "fail"}`}>
                      {result.ok ? <CheckCircle2 size={13} /> : <XCircle size={13} />}
                      <span>
                        {result.ok
                          ? t("models.connected")
                          : t("models.connectionFailed", { message: result.message })}
                      </span>
                    </div>
                  )}
                </div>
                <div className="provider-actions">
                  <button
                    type="button"
                    className="secondary-button"
                    disabled={testingId === provider.id}
                    onClick={() => void test(provider.id)}
                  >
                    <Radar size={14} />
                    {testingId === provider.id ? t("models.testing") : t("models.test")}
                  </button>
                  <button
                    type="button"
                    className="secondary-button"
                    onClick={() => editProvider(provider)}
                  >
                    {t("models.edit")}
                  </button>
                  <button
                    type="button"
                    className="icon-button danger"
                    aria-label={t("models.remove")}
                    onClick={() => void onDelete(provider.id)}
                  >
                    <Trash2 size={15} />
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      )}

      <section className="panel usage-panel">
        <div className="panel-heading">
          <div>
            <span className="section-kicker">{t("models.usageTitle")}</span>
            <span className="panel-subtle">{connectedCount} enabled</span>
          </div>
          <div className="segmented">
            <button
              type="button"
              className={usageGroup === "day" ? "active" : ""}
              onClick={() => setUsageGroup("day")}
            >
              {t("models.byDay")}
            </button>
            <button
              type="button"
              className={usageGroup === "model" ? "active" : ""}
              onClick={() => setUsageGroup("model")}
            >
              {t("models.byModel")}
            </button>
          </div>
        </div>
        {usageLoading ? (
          <div className="muted-line">{t("common.loading")}</div>
        ) : usage.length === 0 ? (
          <div className="muted-line">{t("models.noUsage")}</div>
        ) : (
          <div className="usage-table">
            {usage.map((bucket) => (
              <div className="usage-row" key={`${bucket.bucket}-${bucket.modelLabel}`}>
                <div>
                  <strong>{bucket.bucket}</strong>
                  <span>{bucket.modelLabel}</span>
                </div>
                <div>
                  <strong>{bucket.requests}</strong>
                  <span>{t("models.requests")}</span>
                </div>
                <div>
                  <strong>{bucket.inputTokens + bucket.outputTokens}</strong>
                  <span>{t("models.tokens")}</span>
                </div>
                <div>
                  <strong>
                    {bucket.estimatedCost == null
                      ? t("models.costUnknown")
                      : bucket.estimatedCost === 0
                        ? "0"
                        : bucket.estimatedCost.toFixed(4)}
                  </strong>
                  <span>{t("models.avg", { value: Math.round(bucket.averageDurationMs) })}</span>
                </div>
                <CircleDollarSign size={15} className="usage-icon" />
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}

