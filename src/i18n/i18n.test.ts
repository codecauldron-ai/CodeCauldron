import { describe, expect, it } from "vitest";
import { enUS } from "./en-US";
import { zhCN } from "./zh-CN";

describe("typed interface messages", () => {
  it("keeps identical key sets in Chinese and English", () => {
    expect(Object.keys(zhCN).sort()).toEqual(Object.keys(enUS).sort());
  });

  it("contains no empty or placeholder-looking values", () => {
    for (const dictionary of [zhCN, enUS]) {
      for (const [key, value] of Object.entries(dictionary)) {
        expect(value.trim(), key).not.toBe("");
        expect(value, key).not.toContain("TODO");
      }
    }
  });
});
