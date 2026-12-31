import { open } from "@tauri-apps/plugin-dialog";
import { isTauriRuntime } from "./client";

export async function pickFolder(title: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await open({
    directory: true,
    multiple: false,
    title,
  });
  return typeof selected === "string" ? selected : null;
}
