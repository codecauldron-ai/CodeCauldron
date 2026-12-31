import { useEffect, useRef, useState, type FormEvent, type MouseEvent as ReactMouseEvent } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ArrowUpRight, ChevronDown, Loader2, Mic, Square, X } from "lucide-react";
import type { HeatLevel, OrbContext, OrbPromptInput } from "../lib/types";
import {
  speechRecordingSupported,
  startVoiceRecording,
  type VoiceRecorder,
} from "../lib/speech";
import { OrbSphere } from "./OrbSphere";

type OrbLocale = "zh-CN" | "en-US";

const COPY: Record<
  OrbLocale,
  {
    name: string;
    open: string;
    placeholder: string;
    noProject: string;
    noModel: string;
    bring: string;
    run: string;
    running: string;
    collapse: string;
    close: string;
    empty: string;
    failed: string;
    voiceStart: string;
    voiceStop: string;
    voiceTranscribing: string;
    voiceUnavailable: string;
    voiceTooShort: string;
    voiceEmpty: string;
    voiceFailed: string;
    voicePermission: string;
    voiceNoMic: string;
    heat: Record<HeatLevel, string>;
  }
> = {
  "zh-CN": {
    name: "灵球",
    open: "打开码丹炉灵球",
    placeholder: "说一句要改什么，例如：把登录页做得更清爽",
    noProject: "未选择项目",
    noModel: "离线草稿",
    bring: "只带入",
    run: "补全并打开",
    running: "正在打开",
    collapse: "收起灵球",
    close: "隐藏灵球",
    empty: "先告诉灵球要改什么",
    failed: "灵球暂时没接住，再试一次",
    voiceStart: "语音输入",
    voiceStop: "结束语音输入",
    voiceTranscribing: "正在识别",
    voiceUnavailable: "当前环境不支持麦克风录音",
    voiceTooShort: "录音太短，请多说几个字。",
    voiceEmpty: "没有听清，再说一次。",
    voiceFailed: "语音识别失败，再试一次。",
    voicePermission: "没有麦克风权限，请在系统设置中允许 CodeCauldron 使用麦克风",
    voiceNoMic: "没有检测到可用的麦克风",
    heat: { quick: "快速", standard: "标准", deep: "深度" },
  },
  "en-US": {
    name: "Orb",
    open: "Open CodeCauldron Orb",
    placeholder: "Say what to change, for example: simplify the login page",
    noProject: "No project selected",
    noModel: "Offline draft",
    bring: "Bring in",
    run: "Complete and open",
    running: "Opening",
    collapse: "Collapse Orb",
    close: "Hide Orb",
    empty: "Tell the Orb what to change first",
    failed: "The Orb missed that one. Try again.",
    voiceStart: "Voice input",
    voiceStop: "Stop voice input",
    voiceTranscribing: "Transcribing",
    voiceUnavailable: "Microphone recording is unavailable",
    voiceTooShort: "That recording was too short. Try again.",
    voiceEmpty: "No speech detected. Try again.",
    voiceFailed: "Voice transcription failed. Try again.",
    voicePermission: "Microphone permission is missing. Allow CodeCauldron in Windows settings.",
    voiceNoMic: "No microphone was detected.",
    heat: { quick: "Quick", standard: "Standard", deep: "Deep" },
  },
};

interface PromptOrbProps {
  expanded: boolean;
  onExpandedChange: (expanded: boolean) => void;
  onSubmit: (input: OrbPromptInput) => Promise<void> | void;
  onClose: () => void;
  context?: OrbContext | null;
  locale?: OrbLocale;
  mode?: "window" | "embedded";
  onTranscribeAudio?: (wavBase64: string) => Promise<{ text: string }>;
}

export function PromptOrb({
  expanded,
  onExpandedChange,
  onSubmit,
  onClose,
  context,
  locale = "zh-CN",
  mode = "window",
  onTranscribeAudio,
}: PromptOrbProps) {
  const copy = COPY[locale];
  const [request, setRequest] = useState("");
  const [heat, setHeat] = useState<HeatLevel>("standard");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [voiceState, setVoiceState] = useState<"idle" | "recording" | "transcribing">("idle");
  const inputRef = useRef<HTMLTextAreaElement | null>(null);
  const recorderRef = useRef<VoiceRecorder | null>(null);

  const voiceError = (voiceErrorValue: unknown): string => {
    if (locale === "en-US" && voiceErrorValue && typeof voiceErrorValue === "object") {
      const name = (voiceErrorValue as { name?: unknown }).name;
      if (name === "NotAllowedError" || name === "SecurityError") return copy.voicePermission;
      if (name === "NotFoundError" || name === "DevicesNotFoundError") return copy.voiceNoMic;
    }
    if (typeof voiceErrorValue === "string" && voiceErrorValue.trim()) return voiceErrorValue;
    if (voiceErrorValue && typeof voiceErrorValue === "object") {
      const candidate = voiceErrorValue as { message?: unknown; name?: unknown };
      if (candidate.name === "NotAllowedError" || candidate.name === "SecurityError") {
        return copy.voicePermission;
      }
      if (candidate.name === "NotFoundError" || candidate.name === "DevicesNotFoundError") {
        return copy.voiceNoMic;
      }
      if (typeof candidate.message === "string" && candidate.message.trim()) {
        return candidate.message;
      }
    }
    return copy.voiceFailed;
  };

  useEffect(
    () => () => {
      recorderRef.current?.cancel();
      recorderRef.current = null;
    },
    [],
  );

  useEffect(() => {
    if (expanded || !recorderRef.current) return;
    recorderRef.current.cancel();
    recorderRef.current = null;
    setVoiceState("idle");
  }, [expanded]);

  useEffect(() => {
    if (!expanded) return;
    setError(null);
    const frame = window.requestAnimationFrame(() => inputRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [expanded]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (mode === "embedded") {
        event.preventDefault();
        onClose();
      } else if (expanded) {
        event.preventDefault();
        onExpandedChange(false);
      } else {
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [expanded, mode, onClose, onExpandedChange]);

  const submit = async (autoGenerate: boolean) => {
    const value = request.trim();
    if (!value) {
      setError(copy.empty);
      inputRef.current?.focus();
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await onSubmit({ request: value, heat, autoGenerate });
      setRequest("");
    } catch {
      setError(copy.failed);
    } finally {
      setBusy(false);
    }
  };

  const finishVoice = async () => {
    const active = recorderRef.current;
    if (!active) return;
    recorderRef.current = null;
    setVoiceState("transcribing");
    setError(null);
    try {
      const recorded = await active.stop();
      if (!recorded?.wavBase64) {
        setError(copy.voiceTooShort);
        return;
      }
      if (!onTranscribeAudio) {
        setError(copy.voiceUnavailable);
        return;
      }
      const result = await onTranscribeAudio(recorded.wavBase64);
      const transcript = result.text.trim();
      if (!transcript) {
        setError(copy.voiceEmpty);
        return;
      }
      setRequest((current) => {
        const base = current.trim();
        return base ? `${base} ${transcript}` : transcript;
      });
      window.requestAnimationFrame(() => inputRef.current?.focus());
    } catch (voiceErrorValue) {
      setError(voiceError(voiceErrorValue));
    } finally {
      setVoiceState("idle");
    }
  };

  const toggleVoice = () => {
    if (voiceState === "recording") {
      void finishVoice();
      return;
    }
    if (voiceState === "transcribing" || busy) return;
    if (!onTranscribeAudio || !speechRecordingSupported()) {
      setError(copy.voiceUnavailable);
      return;
    }
    setError(null);
    void startVoiceRecording({
      maxDurationMs: 60_000,
      onAutoStop: () => {
        void finishVoice();
      },
    })
      .then((active) => {
        recorderRef.current = active;
        setVoiceState("recording");
      })
      .catch((voiceErrorValue) => {
        setError(voiceError(voiceErrorValue));
        setVoiceState("idle");
      });
  };

  const startDragging = (event: ReactMouseEvent<HTMLDivElement>) => {
    if (mode !== "window" || event.button !== 0) return;
    event.preventDefault();
    void getCurrentWindow()
      .startDragging()
      .catch(() => undefined);
  };

  if (!expanded) {
    return (
      <div className="orb-pod orb-pod--collapsed">
        <button
          type="button"
          className="orb-visual-button"
          aria-label={copy.open}
          title={copy.open}
          onClick={() => onExpandedChange(true)}
        >
          <OrbSphere size="hero" />
          <span className="orb-collapsed-label">{copy.name}</span>
        </button>
      </div>
    );
  }

  return (
    <div className={`orb-pod orb-pod--expanded orb-pod--${mode}`}>
      <section className="orb-island" aria-label={copy.name}>
        <header className="orb-island-header">
          <div className="orb-drag-zone" onMouseDown={startDragging}>
            <OrbSphere size="compact" active={busy} />
            <div className="orb-title-block">
              <strong>{copy.name}</strong>
              <span>{context?.projectName ?? copy.noProject}</span>
            </div>
          </div>
          <div className="orb-header-actions">
            {mode === "window" && (
              <button
                type="button"
                className="orb-icon-button"
                aria-label={copy.collapse}
                title={copy.collapse}
                onClick={() => onExpandedChange(false)}
              >
                <ChevronDown size={15} />
              </button>
            )}
            <button
              type="button"
              className="orb-icon-button"
              aria-label={copy.close}
              title={copy.close}
              onClick={onClose}
            >
              <X size={15} />
            </button>
          </div>
        </header>

        <div className="orb-signal-row">
          <span className={`orb-signal ${context?.modelName ? "is-ready" : ""}`}>
            <span className="orb-signal-dot" />
            {context?.modelName ?? copy.noModel}
          </span>
          <span className="orb-signal orb-signal--heat">{copy.heat[heat]}</span>
        </div>

        {error && (
          <div className="orb-error" role="alert">
            {error}
          </div>
        )}

        <form
          className="orb-composer"
          onSubmit={(event: FormEvent) => {
            event.preventDefault();
            void submit(true);
          }}
        >
          <textarea
            ref={inputRef}
            value={request}
            rows={2}
            maxLength={2000}
            placeholder={copy.placeholder}
            aria-label={copy.placeholder}
            spellCheck={false}
            onChange={(event) => {
              setRequest(event.target.value);
              if (error) setError(null);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.shiftKey) {
                event.preventDefault();
                if (!busy) void submit(true);
              }
            }}
          />
          <div className="orb-composer-toolbar">
            <div className="orb-toolbar-leading">
              <button
                type="button"
                className={`orb-mic-button ${voiceState !== "idle" ? "is-active" : ""}`}
                aria-label={
                  voiceState === "recording"
                    ? copy.voiceStop
                    : voiceState === "transcribing"
                      ? copy.voiceTranscribing
                      : copy.voiceStart
                }
                aria-pressed={voiceState === "recording"}
                title={
                  voiceState === "recording"
                    ? copy.voiceStop
                    : voiceState === "transcribing"
                      ? copy.voiceTranscribing
                      : copy.voiceStart
                }
                disabled={busy || voiceState === "transcribing"}
                onClick={toggleVoice}
              >
                {voiceState === "transcribing" ? (
                  <Loader2 size={13} className="spin" />
                ) : voiceState === "recording" ? (
                  <Square size={10} fill="currentColor" />
                ) : (
                  <Mic size={14} />
                )}
              </button>
              <div className="orb-heat" role="group" aria-label="Heat level">
                {(["quick", "standard", "deep"] as HeatLevel[]).map((level) => (
                  <button
                    type="button"
                    key={level}
                    className={heat === level ? "active" : ""}
                    aria-pressed={heat === level}
                    onClick={() => setHeat(level)}
                  >
                    {copy.heat[level]}
                  </button>
                ))}
              </div>
            </div>
            <div className="orb-actions">
              <button
                type="button"
                className="orb-bring-button"
                disabled={busy || !request.trim()}
                onClick={() => void submit(false)}
              >
                {copy.bring}
              </button>
              <button
                type="submit"
                className="orb-run-button"
                disabled={busy || !request.trim()}
              >
                {busy ? <Loader2 size={14} className="spin" /> : <ArrowUpRight size={14} />}
                {busy ? copy.running : copy.run}
              </button>
            </div>
          </div>
        </form>
      </section>
    </div>
  );
}
