import { afterEach, describe, expect, it } from "vitest";
import {
  finishSkillImport,
  getSkillImportSnapshot,
  resetSkillImportGateForTests,
  startSkillImport,
  updateSkillImportStage,
} from "./skillImportGate";

afterEach(() => {
  resetSkillImportGateForTests();
});

describe("skill import notification store", () => {
  it("keeps one attempt owner per repo and preserves independent concurrent notices", () => {
    const key = "owner/repo";
    const first = startSkillImport(key);
    expect(first).not.toBeNull();
    expect(startSkillImport(key)).toBeNull();

    const otherKey = "owner/other";
    const other = startSkillImport(otherKey);
    expect(other).not.toBeNull();
    expect(updateSkillImportStage(key, first!, "extracting")).toBe(true);
    expect(updateSkillImportStage(key, first! + 1000, "importing")).toBe(false);

    expect(finishSkillImport(key, first!, { kind: "ok", text: "first done" })).toBe(true);
    expect(finishSkillImport(key, first!, { kind: "error", text: "stale error" })).toBe(false);
    expect(getSkillImportSnapshot().notifications[key]).toMatchObject({
      attempt: first,
      kind: "ok",
      text: "first done",
    });

    const second = startSkillImport(key);
    expect(second).not.toBeNull();
    expect(second).not.toBe(first);
    expect(getSkillImportSnapshot().notifications[key]).toBeUndefined();
    expect(finishSkillImport(key, first!, { kind: "error", text: "stale error" })).toBe(false);
    expect(getSkillImportSnapshot().notifications[key]).toBeUndefined();

    expect(finishSkillImport(key, second!, { kind: "error", text: "second failed" })).toBe(true);
    expect(finishSkillImport(otherKey, other!, { kind: "ok", text: "other done" })).toBe(true);
    expect(getSkillImportSnapshot().notifications).toMatchObject({
      [key]: { attempt: second, kind: "error", text: "second failed" },
      [otherKey]: { attempt: other, kind: "ok", text: "other done" },
    });
  });
});
