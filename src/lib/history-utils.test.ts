import { describe, expect, it } from "vitest";
import { HISTORY_PAGE_SIZE, appendHistoryPage, hasNextHistoryPage } from "./history-utils";
import type { GenerationRecord } from "./types";

function record(id: string): GenerationRecord {
  return { id } as GenerationRecord;
}

describe("history pagination helpers", () => {
  it("requests another page only for a full 50-row page", () => {
    const full = Array.from({ length: HISTORY_PAGE_SIZE }, (_, index) => record(`full-${index}`));
    expect(hasNextHistoryPage(full)).toBe(true);
    expect(hasNextHistoryPage(full.slice(0, HISTORY_PAGE_SIZE - 1))).toBe(false);
  });

  it("appends a page without duplicating records already on screen", () => {
    const merged = appendHistoryPage(
      [record("a"), record("b")],
      [record("b"), record("c"), record("c")],
    );
    expect(merged.map((item) => item.id)).toEqual(["a", "b", "c"]);
  });
});
