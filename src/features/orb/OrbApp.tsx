import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { PromptOrb } from "../../components/PromptOrb";
import { isTauriRuntime } from "../../lib/client";
import type { OrbContext, OrbPromptInput, SpeechResult } from "../../lib/types";

export function OrbApp() {
  const desktop = isTauriRuntime();
  const [expanded, setExpanded] = useState(false);
  const [context, setContext] = useState<OrbContext | null>(null);

  const refreshContext = async () => {
    if (!desktop) {
      setContext({ projectName: "shop-web", modelName: "Magpie · demo", locale: "zh-CN" });
      return;
    }
    try {
      setContext(await invoke<OrbContext>("get_orb_context"));
    } catch {
      setContext(null);
    }
  };

  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listen("orb://reset", () => {
      if (!disposed) setExpanded(false);
    }).then((dispose) => {
      if (disposed) dispose();
      else unlisten = dispose;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const changeExpanded = (next: boolean) => {
    if (!desktop) {
      setExpanded(next);
      if (next) void refreshContext();
      return;
    }
    void (async () => {
      try {
        await invoke("set_orb_window_expanded", { expanded: next });
        setExpanded(next);
        if (next) void refreshContext();
      } catch {
        setExpanded(false);
      }
    })();
  };

  const close = () => {
    if (desktop) void invoke("hide_orb_window").catch(() => undefined);
    setExpanded(false);
  };

  const submit = async (input: OrbPromptInput) => {
    if (!desktop) {
      setExpanded(false);
      return;
    }
    await invoke("send_orb_prompt", {
      request: input.request,
      heat: input.heat,
      autoGenerate: input.autoGenerate,
    });
    setExpanded(false);
  };

  const transcribeAudio = async (wavBase64: string) => {
    if (!desktop) return { text: "把登录页做得更清爽" };
    const result = await invoke<SpeechResult>("transcribe_audio", { wavBase64 });
    return { text: result.text };
  };

  return (
    <main className={`orb-window ${expanded ? "is-expanded" : "is-collapsed"}`}>
      <PromptOrb
        mode="window"
        expanded={expanded}
        onExpandedChange={changeExpanded}
        onSubmit={submit}
        onClose={close}
        onTranscribeAudio={transcribeAudio}
        context={context}
        locale={context?.locale ?? "zh-CN"}
      />
    </main>
  );
}
