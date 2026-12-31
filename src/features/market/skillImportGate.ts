import type { SkillImportStage } from "../../lib/types";

interface ActiveSkillImport {
  stage: SkillImportStage;
  token: number;
}

export interface SkillImportNotification {
  attempt: number;
  kind: "ok" | "error";
  text: string;
}

export interface SkillImportSnapshot {
  active: Readonly<Record<string, SkillImportStage>>;
  notifications: Readonly<Record<string, SkillImportNotification>>;
}

const activeImports = new Map<string, ActiveSkillImport>();
const listeners = new Set<() => void>();
let nextToken = 0;
let notifications: Readonly<Record<string, SkillImportNotification>> = Object.freeze({});
let snapshot: SkillImportSnapshot = Object.freeze({
  active: Object.freeze({}),
  notifications,
});

function publishSnapshot() {
  const nextActive: Record<string, SkillImportStage> = {};
  for (const [key, attempt] of activeImports) {
    nextActive[key] = attempt.stage;
  }
  snapshot = Object.freeze({
    active: Object.freeze(nextActive),
    notifications,
  });
  for (const listener of listeners) {
    listener();
  }
}

export function skillImportKey(url: string): string {
  const trimmed = url.trim();
  try {
    const parsed = new URL(trimmed);
    const segments = parsed.pathname.split("/").filter(Boolean);
    if (
      parsed.protocol === "https:" &&
      parsed.hostname.toLowerCase() === "github.com" &&
      segments.length >= 2
    ) {
      return `${segments[0].toLowerCase()}/${segments[1].replace(/\.git$/i, "").toLowerCase()}`;
    }
  } catch {
  }
  return trimmed;
}

export function startSkillImport(key: string): number | null {
  if (activeImports.has(key)) return null;
  if (key in notifications) {
    const next = { ...notifications };
    delete next[key];
    notifications = Object.freeze(next);
  }
  const token = ++nextToken;
  activeImports.set(key, { stage: "downloading", token });
  publishSnapshot();
  return token;
}

export function updateSkillImportStage(key: string, token: number, stage: SkillImportStage): boolean {
  const active = activeImports.get(key);
  if (!active || active.token !== token) return false;
  if (active.stage === stage) return true;
  activeImports.set(key, { stage, token });
  publishSnapshot();
  return true;
}

export function finishSkillImport(
  key: string,
  token: number,
  notification: Omit<SkillImportNotification, "attempt">,
): boolean {
  const active = activeImports.get(key);
  if (!active || active.token !== token) return false;
  activeImports.delete(key);
  notifications = Object.freeze({
    ...notifications,
    [key]: Object.freeze({ attempt: token, ...notification }),
  });
  publishSnapshot();
  return true;
}

export function subscribeSkillImports(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getSkillImportSnapshot(): SkillImportSnapshot {
  return snapshot;
}

export function resetSkillImportGateForTests() {
  activeImports.clear();
  notifications = Object.freeze({});
  publishSnapshot();
}
