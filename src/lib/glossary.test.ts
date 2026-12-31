import { describe, expect, it } from "vitest";
import {
  GLOSSARY_CATEGORIES,
  GLOSSARY_TERMS,
  activeGlossaryTerms,
  matchedGlossaryTerms,
  replaceTermInSections,
} from "./glossary";
import type { PromptSectionValue } from "./types";

describe("programming glossary", () => {
  it("covers six categories with at least thirty terms each", () => {
    expect(GLOSSARY_CATEGORIES).toHaveLength(6);
    for (const category of GLOSSARY_CATEGORIES) {
      const terms = GLOSSARY_TERMS.filter((term) => term.category === category);
      expect(terms.length).toBeGreaterThanOrEqual(30);
      expect(terms.every((term) => term.explanation.length > 8)).toBe(true);
      expect(terms.every((term) => term.replacements.length > 0)).toBe(true);
    }
  });

  it("finds matched terms and hides disabled built-ins", () => {
    const terms = activeGlossaryTerms({
      custom: [],
      hidden: ["frontend_visual:视觉层次"],
    });
    expect(terms.some((term) => term.term === "视觉层次")).toBe(false);
    const sections: PromptSectionValue[] = [
      {
        key: "requirements",
        title: "要求",
        body: "调整视觉层次，并补齐单元测试。",
        locked: false,
      },
    ];
    const matched = matchedGlossaryTerms(sections, terms);
    expect(matched.some((term) => term.term === "单元测试")).toBe(true);
  });

  it("replaces only unlocked section bodies", () => {
    const sections: PromptSectionValue[] = [
      {
        key: "goal",
        title: "目标",
        body: "提升视觉层次。",
        locked: true,
      },
      {
        key: "requirements",
        title: "要求",
        body: "调整视觉层次，检查视觉层次。",
        locked: false,
      },
    ];
    const next = replaceTermInSections(sections, "视觉层次", "信息层级");
    expect(next[0].body).toBe("提升视觉层次。");
    expect(next[1].body).toBe("调整信息层级，检查信息层级。");
  });
});
