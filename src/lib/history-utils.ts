import type { GenerationRecord } from "./types";

export const HISTORY_PAGE_SIZE = 50;

export function hasNextHistoryPage(rows: GenerationRecord[]): boolean {
  return rows.length === HISTORY_PAGE_SIZE;
}

export function appendHistoryPage(
  current: GenerationRecord[],
  next: GenerationRecord[],
): GenerationRecord[] {
  const seen = new Set(current.map((record) => record.id));
  return [
    ...current,
    ...next.filter((record) => {
      if (seen.has(record.id)) return false;
      seen.add(record.id);
      return true;
    }),
  ];
}
