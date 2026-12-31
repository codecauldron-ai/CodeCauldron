import type { CcClient } from "./client";
import { isTauriRuntime } from "./client";
import { BrowserMockClient } from "./browser-mock-client";
import { TauriClient } from "./tauri-client";

let client: CcClient | null = null;

export function getCcClient(): CcClient {
  if (!client) {
    client = isTauriRuntime() ? new TauriClient() : new BrowserMockClient();
  }
  return client;
}

