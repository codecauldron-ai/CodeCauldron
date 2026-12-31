import type {
  Citation,
  HeatLevel,
  ProjectContextCard,
  PromptSectionValue,
  QualityScore,
} from "./types";

export function renderPrompt(sections: PromptSectionValue[]): string {
  return (
    sections
      .map((section, index) => `## ${index + 1}. ${section.title}\n\n${section.body.trim()}`)
      .join("\n\n") + "\n"
  );
}

export function recomputeScore(
  sections: PromptSectionValue[],
  citations: Citation[],
  heat: HeatLevel,
): QualityScore {
  const body = (key: string) => sections.find((section) => section.key === key)?.body ?? "";
  const goal = body("goal");
  const background = body("background");
  const requirements = body("requirements");
  const constraints = body("constraints");
  const acceptance = body("acceptance");
  const workflow = body("workflow");
  const missing: string[] = [];

  let goalClarity = 3;
  if (goal.length >= 18) goalClarity += 2;
  if (/实现|修复|优化|重构|添加|新增|删除|更新|改造|重做|美化|提升|调整|补齐|implement|fix|add|update|refactor|improve|redesign/i.test(goal)) {
    goalClarity += 2;
  }
  if (/可验证|可复现|verifiable|reproducible/i.test(goal)) goalClarity += 2;
  if (goal.length >= 32) goalClarity += 1;
  if (workflow.length < 24) goalClarity = Math.max(0, goalClarity - 1);
  goalClarity = Math.min(10, goalClarity);
  if (goalClarity < 8) missing.push("goal");

  let contextSufficiency = 2;
  if (citations.length) contextSufficiency += 3;
  contextSufficiency += Math.min(4, citations.length);
  if (background.length > 30) contextSufficiency += 1;
  if (citations.some((citation) => background.includes(citation.relativePath))) contextSufficiency += 1;
  contextSufficiency = Math.min(10, contextSufficiency);
  if (contextSufficiency < 8) missing.push("context");

  const constraintWords = /不|禁止|仅|只|保留|兼容|不得|不要|must|do not|only|preserve|without|keep/i;
  let constraintCompleteness = 2;
  if (constraints.length >= 24) constraintCompleteness += 2;
  if (constraintWords.test(constraints)) constraintCompleteness += 2;
  if (/依赖|接口|路由|主题|范围|dependency|contract|scope|route/i.test(constraints)) {
    constraintCompleteness += 2;
  }
  if (/兼容|安全|密钥|命令|确认|compatibility|security|secret|confirm/i.test(constraints)) {
    constraintCompleteness += 1;
  }
  if (constraints.trim()) constraintCompleteness += 1;
  constraintCompleteness = Math.min(10, constraintCompleteness);
  if (constraintCompleteness < 8) missing.push("constraints");

  let acceptanceTestability = 2;
  if (/测试|命令|输出|截图|录屏|复现|日志|构建|test|command|output|screenshot|recording|reproduce|build/i.test(acceptance)) {
    acceptanceTestability += 3;
  }
  if (acceptance.includes("- [ ]") || acceptance.includes("□")) acceptanceTestability += 2;
  if (/npm |pnpm |cargo |pytest|go test|dotnet test|mvn |vitest/i.test(acceptance)) {
    acceptanceTestability += 2;
  }
  if (/截图|录屏|screenshot|recording|退出码|exit code/i.test(acceptance)) {
    acceptanceTestability += 1;
  }
  acceptanceTestability = Math.min(10, acceptanceTestability);
  if (acceptanceTestability < 8) missing.push("acceptance");
  if (requirements.length < 30) missing.push("requirements");
  if (workflow.length < 24) missing.push("workflow");

  if (heat === "quick") {
    constraintCompleteness = Math.min(constraintCompleteness, 8);
    acceptanceTestability = Math.min(acceptanceTestability, 8);
  }

  return {
    goalClarity,
    contextSufficiency,
    constraintCompleteness,
    acceptanceTestability,
    total: goalClarity + contextSufficiency + constraintCompleteness + acceptanceTestability,
    missing,
  };
}

function missingLabel(code: string, locale: "zh-CN" | "en-US"): string {
  const labels: Record<string, [string, string]> = {
    goal: ["目标还缺少可验证的完成状态", "Goal lacks a verifiable completion state"],
    context: ["没有检索到真实相关文件，需要先定位项目入口", "No real relevant files were retrieved; locate the project entry first"],
    constraints: ["约束还没有写明修改范围、依赖边界或兼容要求", "Constraints lack scope, dependency, or compatibility boundaries"],
    acceptance: ["验收项还缺少命令、测试输出或截图等可核验证据", "Acceptance lacks commands, test output, or screenshot evidence"],
    requirements: ["具体要求过于简略，需要拆成可执行条目", "Requirements need executable, concrete items"],
    workflow: ["工作方式需要说明复述、提问、改动范围和验证顺序", "Working agreement needs restate, question, scope, and verification order"],
  };
  return labels[code]?.[locale === "zh-CN" ? 0 : 1] ?? code;
}

export function missingMessages(score: QualityScore, locale: "zh-CN" | "en-US"): string[] {
  return score.missing.map((code) => missingLabel(code, locale));
}

export function fillDeterministic(
  input: PromptSectionValue[],
  context: ProjectContextCard | null,
  citations: Citation[],
  locale: "zh-CN" | "en-US",
): { sections: PromptSectionValue[]; notes: string[] } {
  const zh = locale === "zh-CN";
  const sections = input.map((section) => ({ ...section }));
  const notes: string[] = [];
  const section = (key: PromptSectionValue["key"]) =>
    sections.find((item) => item.key === key);

  const background = section("background");
  if (background && !background.locked) {
    if (context && !context.rules.length && !/尚无专门规则|No dedicated rule/.test(background.body)) {
      background.body += zh
        ? "\n当前未发现专门规则文件，以仓库现有代码风格和测试为准。"
        : "\nNo dedicated rule file was found; follow the repository's existing style and tests.";
      notes.push(zh ? "补充了规则缺失时的依据" : "Noted the fallback for missing rules");
    }
    if (!citations.length && !/未命中|No directly relevant/.test(background.body)) {
      background.body += zh
        ? "\n关键词检索未命中直接相关文件，需先从真实目录和入口文件定位范围。"
        : "\nKeyword retrieval found no directly relevant file; locate scope from the real tree and entry files first.";
      notes.push(zh ? "补充了上下文缺口说明" : "Noted the context gap");
    }
  }

  const constraints = section("constraints");
  if (constraints && !constraints.locked) {
    if (!/确认|confirm/i.test(constraints.body)) {
      constraints.body += zh
        ? "\n- 任何命令、范围扩张或新增依赖在执行前必须取得明确确认。"
        : "\n- Obtain explicit confirmation before commands, scope expansion, or new dependencies.";
      notes.push(zh ? "补充了显式确认边界" : "Added explicit confirmation boundaries");
    }
    if (!/兼容|compatib/i.test(constraints.body)) {
      constraints.body += zh
        ? "\n- 保持现有公共接口、数据格式和相邻模块行为兼容。"
        : "\n- Preserve compatibility with public interfaces, data formats, and adjacent modules.";
      notes.push(zh ? "补充了兼容性边界" : "Added compatibility boundaries");
    }
  }

  const acceptance = section("acceptance");
  if (acceptance && !acceptance.locked) {
    if (!acceptance.body.includes("- [ ]")) {
      acceptance.body += zh
        ? "\n- [ ] 附可复现命令、退出码和原始输出。"
        : "\n- [ ] Attach reproducible commands, exit codes, and raw output.";
      notes.push(zh ? "补充了可勾选验收项" : "Added checklist evidence");
    }
    if (!/截图|录屏|screenshot|recording|原始输出|raw output/i.test(acceptance.body)) {
      acceptance.body += zh
        ? "\n- [ ] 附截图、录屏或命令输出，口头完成不算验收。"
        : "\n- [ ] Attach screenshots, recordings, or command output; verbal completion is not acceptance.";
      notes.push(zh ? "补充了验收证据" : "Added acceptance evidence");
    }
  }

  const workflow = section("workflow");
  if (workflow && !workflow.locked && workflow.body.length < 48) {
    workflow.body += zh
      ? "\n- 先复述理解；信息不足时每次只问一个关键问题；改动小而准；完成后逐项验证。"
      : "\n- Restate first; ask one critical question at a time; keep changes small; verify every item.";
    notes.push(zh ? "补充了工作方式" : "Added the working agreement");
  }

  return { sections, notes };
}

