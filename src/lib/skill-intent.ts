import type { MarketSkill, SkillRecord } from "./types";

export interface IntentGroup {
  id: string;
  keywords: string[];
  triggers: string[];
  searchQuery: string;
}

export interface IntentMatch {
  group: IntentGroup;
  keywords: string[];
}

export const INTENT_GROUPS: IntentGroup[] = [
  {
    id: "api",
    keywords: ["接口", "请求", "响应", "状态码", "后端", "api", "endpoint", "500", "404"],
    triggers: ["接口", "api", "endpoint", "请求", "响应", "后端"],
    searchQuery: "api code review",
  },
  {
    id: "ui",
    keywords: ["美化", "样式", "页面", "界面", "登录页", "登录", "布局", "视觉", "排版", "ui", "css"],
    triggers: ["美化", "界面", "样式", "页面", "登录", "视觉", "ui", "css", "设计"],
    searchQuery: "frontend ui design",
  },
  {
    id: "image",
    keywords: ["生图", "图片", "海报", "视频", "图像", "插画", "绘图"],
    triggers: ["生图", "图片", "图像", "视频", "海报"],
    searchQuery: "image generation",
  },
  {
    id: "debug",
    keywords: ["报错", "错误", "异常", "崩溃", "bug", "error", "修复", "失败", "不生效"],
    triggers: ["报错", "错误", "异常", "崩溃", "bug", "error", "修复", "排错"],
    searchQuery: "debugging code review",
  },
  {
    id: "testing",
    keywords: ["测试", "用例", "单测", "覆盖率"],
    triggers: ["测试", "用例", "单元测试", "testing"],
    searchQuery: "testing",
  },
  {
    id: "database",
    keywords: ["数据库", "sql", "表结构", "慢查询", "索引"],
    triggers: ["数据库", "sql", "查询", "database"],
    searchQuery: "database sql",
  },
  {
    id: "performance",
    keywords: ["性能", "很慢", "卡顿", "耗时", "内存"],
    triggers: ["性能", "慢", "优化", "内存"],
    searchQuery: "performance optimization",
  },
  {
    id: "security",
    keywords: ["安全", "漏洞", "越权", "注入", "权限"],
    triggers: ["安全", "漏洞", "越权", "注入", "权限"],
    searchQuery: "security audit",
  },
  {
    id: "docs",
    keywords: ["文档", "readme", "说明"],
    triggers: ["文档", "readme", "docs"],
    searchQuery: "documentation",
  },
  {
    id: "refactor",
    keywords: ["重构", "拆分", "解耦"],
    triggers: ["重构", "拆分", "解耦", "refactor"],
    searchQuery: "code review",
  },
  {
    id: "marketing",
    keywords: ["营销", "文案", "seo", "小红书"],
    triggers: ["营销", "文案", "seo", "marketing"],
    searchQuery: "marketing copywriting",
  },
  {
    id: "android",
    keywords: ["安卓", "android", "apk"],
    triggers: ["安卓", "android", "apk"],
    searchQuery: "android",
  },
  {
    id: "devops",
    keywords: ["部署", "docker", "容器"],
    triggers: ["部署", "docker", "容器"],
    searchQuery: "devops docker",
  },
];

function includesKeyword(text: string, keyword: string): boolean {
  const needle = keyword.toLowerCase();
  if (/^[a-z0-9]+$/.test(needle)) {
    const escaped = needle.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    return new RegExp(`(^|[^a-z0-9])${escaped}([^a-z0-9]|$)`).test(text);
  }
  return text.includes(needle);
}

export function detectIntentGroups(request: string): IntentMatch[] {
  const lower = request.toLowerCase();
  const matches: IntentMatch[] = [];
  for (const group of INTENT_GROUPS) {
    const keywords = group.keywords.filter((keyword) => includesKeyword(lower, keyword));
    if (keywords.length > 0) matches.push({ group, keywords });
  }
  return matches;
}

export function intentSearchQuery(request: string): string | null {
  const matches = detectIntentGroups(request);
  if (matches.length === 0) return null;
  const sorted = [...matches].sort(
    (left, right) => right.keywords.length - left.keywords.length,
  );
  return sorted[0].group.searchQuery;
}

export function intentTriggers(request: string): string[] {
  const matches = detectIntentGroups(request).sort(
    (left, right) => right.keywords.length - left.keywords.length,
  );
  const terms: string[] = [];
  for (const match of matches.slice(0, 2)) {
    for (const keyword of match.keywords) {
      const cleaned = keyword.trim();
      if (cleaned.length >= 2 && !terms.includes(cleaned)) terms.push(cleaned);
    }
  }
  return terms.slice(0, 8);
}

export function skillMatchesRequest(skill: SkillRecord, request: string): boolean {
  if (!skill.enabled) return false;
  const lower = request.toLowerCase();
  if (skill.triggers.some((trigger) => trigger.trim() && includesKeyword(lower, trigger.trim()))) {
    return true;
  }
  const expandedIntent = detectIntentGroups(request)
    .flatMap((match) => match.group.triggers)
    .join(" ")
    .toLowerCase();
  return skill.triggers.some(
    (trigger) =>
      trigger.trim().length >= 2 && includesKeyword(expandedIntent, trigger.trim()),
  );
}

export function autoMatchedSkills(request: string, skills: SkillRecord[]): SkillRecord[] {
  return skills.filter(
    (skill) => skill.id !== "builtin-pstack" && skillMatchesRequest(skill, request),
  );
}

export function rankSuggestionItems(
  items: MarketSkill[],
  request: string,
): MarketSkill[] {
  const matches = detectIntentGroups(request);
  const terms = new Set<string>();
  for (const match of matches.slice(0, 2)) {
    for (const keyword of match.keywords) terms.add(keyword.toLowerCase());
    for (const trigger of match.group.triggers) terms.add(trigger.toLowerCase());
  }
  const scored = items.map((item) => {
    const haystack = [
      item.repo,
      item.descriptionEn,
      item.descriptionZh,
      item.categoryEn,
      item.categoryZh,
      ...item.topics,
    ]
      .join(" ")
      .toLowerCase();
    let score = 0;
    for (const term of terms) {
      if (term.length >= 2 && haystack.includes(term)) score += 1;
    }
    return { item, score };
  });
  scored.sort((left, right) => right.score - left.score || right.item.stars - left.item.stars);
  return scored.filter((entry) => entry.score > 0).map((entry) => entry.item);
}

const INTENT_CATEGORY: Record<string, string> = {
  api: "coding",
  ui: "design",
  image: "image_video",
  debug: "coding",
  testing: "coding",
  database: "data_business",
  performance: "coding",
  security: "security_legal",
  docs: "productivity",
  refactor: "coding",
  marketing: "writing_marketing",
  android: "coding",
  devops: "coding",
};

export function suggestMarketItems(items: MarketSkill[], request: string): MarketSkill[] {
  const ranked = rankSuggestionItems(items, request);
  if (ranked.length > 0) return ranked.slice(0, 3);
  const matches = detectIntentGroups(request).sort(
    (left, right) => right.keywords.length - left.keywords.length,
  );
  for (const match of matches) {
    const category = INTENT_CATEGORY[match.group.id];
    if (!category) continue;
    const inCategory = items
      .filter((item) => item.category === category)
      .sort((left, right) => right.stars - left.stars);
    if (inCategory.length > 0) return inCategory.slice(0, 3);
  }
  return [];
}
