import { describe, expect, it } from "vitest";
import type { MarketSkill, SkillRecord } from "./types";
import {
  autoMatchedSkills,
  detectIntentGroups,
  intentSearchQuery,
  intentTriggers,
  rankSuggestionItems,
} from "./skill-intent";

function skill(partial: Partial<SkillRecord> & { id: string; name: string }): SkillRecord {
  return {
    description: "",
    triggers: [],
    scenarios: [],
    instruction: "instruction",
    source: "test",
    license: "MIT",
    version: "1.0.0",
    enabled: true,
    priority: 50,
    builtin: false,
    contentHash: "hash",
    ...partial,
  };
}

function market(partial: Partial<MarketSkill> & { id: string; repo: string; stars: number }): MarketSkill {
  return {
    name: partial.repo,
    url: `https://github.com/${partial.repo}`,
    descriptionEn: "",
    descriptionZh: "",
    forks: 0,
    topics: [],
    category: "other",
    categoryZh: "其他",
    categoryEn: "Other",
    access: "free",
    curated: false,
    ...partial,
  };
}

describe("skill intent recognition", () => {
  it("maps an API bug request to the API recipe and search intent", () => {
    const request = "这个接口老报错，修一下";
    expect(intentSearchQuery(request)).toBe("api code review");
    expect(intentTriggers(request)).toContain("接口");
    const skills = [
      skill({ id: "builtin-api", name: "接口丹方", triggers: ["接口", "api"] }),
      skill({ id: "builtin-pstack", name: "默认", triggers: ["默认"] }),
    ];
    const matched = autoMatchedSkills(request, skills);
    expect(matched.map((item) => item.id)).toEqual(["builtin-api"]);
  });

  it("does not treat the ui inside build as a UI request", () => {
    const ids = detectIntentGroups("build the project").map((match) => match.group.id);
    expect(ids).not.toContain("ui");
  });

  it("does not auto-select a UI recipe for an API error because UI mentions responsive layout", () => {
    const skills = [
      skill({
        id: "builtin-ui-taste",
        name: "UI 审美丹方",
        triggers: ["美化", "样式", "页面", "界面", "布局", "视觉", "ui", "css"],
        scenarios: ["前端视觉", "页面美化", "响应式约束"],
      }),
      skill({
        id: "builtin-debug",
        name: "排错丹方",
        triggers: ["报错", "错误", "异常", "修复"],
      }),
    ];
    expect(autoMatchedSkills("接口老是报错，帮我修复", skills).map((item) => item.id)).toEqual([
      "builtin-debug",
    ]);
  });

  it("still matches installed English skill triggers", () => {
    const skills = [
      skill({ id: "local-design", name: "taste", triggers: ["design system"], enabled: true }),
      skill({ id: "local-off", name: "disabled", triggers: ["login"], enabled: false }),
    ];
    expect(autoMatchedSkills("refresh the design system", skills).map((item) => item.id)).toEqual([
      "local-design",
    ]);
    expect(autoMatchedSkills("fix login", skills)).toEqual([]);
  });

  it("ranks marketplace suggestions by relevance before stars", () => {
    const items = [
      market({ id: "image", repo: "someone/image-skill", stars: 900, descriptionEn: "Image generation skill" }),
      market({ id: "api", repo: "someone/api-review", stars: 50, descriptionEn: "API code review skill for endpoints" }),
    ];
    const ranked = rankSuggestionItems(items, "接口返回 500 报错");
    expect(ranked[0].repo).toBe("someone/api-review");
  });
});
