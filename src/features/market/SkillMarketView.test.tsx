import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nProvider } from "../../i18n";
import type {
  MarketPayload,
  MarketSkill,
  SkillImportStage,
  SkillRecord,
} from "../../lib/types";
import { SkillMarketView } from "./SkillMarketView";
import { resetSkillImportGateForTests } from "./skillImportGate";

afterEach(() => {
  cleanup();
  resetSkillImportGateForTests();
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function makeMarketSkill(id: string, repo: string, stars: number): MarketSkill {
  return {
    id: `github:${repo}`,
    repo,
    name: id,
    url: `https://github.com/${repo}`,
    descriptionEn: `English ${id}`,
    descriptionZh: `中文 ${id}`,
    stars,
    forks: 1,
    language: "TypeScript",
    topics: ["agent-skills"],
    category: "coding",
    categoryZh: "写代码",
    categoryEn: "Coding",
    access: "free",
    license: "MIT",
    updatedAt: "2026-12-31T00:00:00Z",
    curated: true,
  };
}

function makePayload(): MarketPayload {
  return {
    items: [
      makeMarketSkill("one", "owner/one", 20),
      makeMarketSkill("two", "owner/two", 10),
    ],
    fetchedAt: "2026-12-31T00:00:00Z",
    scanned: 2,
    categories: [{ key: "coding", labelZh: "写代码", labelEn: "Coding", count: 2 }],
    queries: [],
    warnings: [],
    stale: false,
    origin: "bundled",
  };
}

function makeSkill(id: string): SkillRecord {
  return {
    id,
    name: `Skill ${id}`,
    description: "Fixture",
    triggers: [id],
    scenarios: [],
    instruction: "Use the fixture.",
    source: `https://github.com/owner/${id}`,
    sourceRevision: "0123456789abcdef0123456789abcdef01234567",
    license: "MIT",
    version: "1.0.0",
    enabled: true,
    priority: 150,
    builtin: false,
    contentHash: `hash-${id}`,
  };
}

function renderMarket(
  onImport: (
    url: string,
    onProgress?: (stage: SkillImportStage) => void,
  ) => Promise<SkillRecord>,
  payload = makePayload(),
) {
  return render(
    <I18nProvider initialLocale="zh-CN">
      <SkillMarketView
        onLoad={vi.fn(async () => payload)}
        onSearch={vi.fn(async () => payload)}
        onOpenUrl={vi.fn(async () => undefined)}
        onImport={onImport}
        onCopy={vi.fn(async () => true)}
      />
    </I18nProvider>,
  );
}

describe("SkillMarketView GitHub import state", () => {
  it("shows stages, displays recovery text, and resets after rejection", async () => {
    const pending = deferred<SkillRecord>();
    let report: ((stage: SkillImportStage) => void) | undefined;
    const onImport = vi.fn(
      (_url: string, onProgress?: (stage: SkillImportStage) => void) => {
        report = onProgress;
        return pending.promise;
      },
    );
    renderMarket(onImport);

    const article = (await screen.findByText("owner/one")).closest("article");
    expect(article).not.toBeNull();
    const button = within(article!).getByRole("button", { name: "导入丹方" });
    fireEvent.click(button);

    expect(onImport).toHaveBeenCalledTimes(1);
    expect(button).toBeDisabled();
    expect(button).toHaveTextContent("下载归档...");

    act(() => report?.("validating"));
    expect(button).toHaveTextContent("校验归档...");
    act(() => report?.("extracting"));
    expect(button).toHaveTextContent("解包丹方...");

    act(() => {
      pending.reject({
        code: "GITHUB_ARCHIVE_TOO_LARGE",
        message: "GitHub 仓库归档超过 128 MiB 安全上限，已停止导入",
        recovery: "请移除仓库中的大型媒体和构建产物后重试，或将所需丹方保存为本地文件夹后使用本地导入。",
      });
    });

    await waitFor(() => expect(button).toBeEnabled());
    expect(button).toHaveTextContent("导入丹方");
    expect(within(article!).getByRole("status")).toHaveTextContent(
      "GitHub 仓库归档超过 128 MiB 安全上限，已停止导入 请移除仓库中的大型媒体和构建产物后重试，或将所需丹方保存为本地文件夹后使用本地导入。",
    );
  });

  it("keeps concurrent row state independent and ignores duplicate row starts", async () => {
    const pending = new Map<string, ReturnType<typeof deferred<SkillRecord>>>();
    const reports = new Map<string, (stage: SkillImportStage) => void>();
    const onImport = vi.fn(
      (url: string, onProgress?: (stage: SkillImportStage) => void) => {
        const next = deferred<SkillRecord>();
        pending.set(url, next);
        if (onProgress) reports.set(url, onProgress);
        return next.promise;
      },
    );
    renderMarket(onImport);

    const firstArticle = (await screen.findByText("owner/one")).closest("article");
    const secondArticle = screen.getByText("owner/two").closest("article");
    const firstButton = within(firstArticle!).getByRole("button", { name: "导入丹方" });
    const secondButton = within(secondArticle!).getByRole("button", { name: "导入丹方" });

    fireEvent.click(firstButton);
    fireEvent.click(firstButton);
    fireEvent.click(secondButton);
    expect(onImport).toHaveBeenCalledTimes(2);
    expect(firstButton).toBeDisabled();
    expect(secondButton).toBeDisabled();

    act(() => reports.get("https://github.com/owner/two")?.("extracting"));
    expect(firstButton).toHaveTextContent("下载归档...");
    expect(secondButton).toHaveTextContent("解包丹方...");

    await act(async () => {
      pending.get("https://github.com/owner/one")?.resolve(makeSkill("one"));
      await Promise.resolve();
    });
    await waitFor(() => expect(firstButton).toBeEnabled());
    expect(secondButton).toBeDisabled();
    expect(secondButton).toHaveTextContent("解包丹方...");
    expect(within(firstArticle!).getByRole("status")).toHaveTextContent(
      "已导入丹方：Skill one",
    );
    expect(within(secondArticle!).queryByRole("status")).not.toBeInTheDocument();

    act(() => {
      pending.get("https://github.com/owner/two")?.reject({
        message: "丹方归档待读取内容总量超过 5 MiB 安全上限",
        recovery: "请缩小 SKILL.md，或改用只包含所需丹方的子目录链接。",
      });
    });
    await waitFor(() => expect(secondButton).toBeEnabled());
    expect(secondButton).toHaveTextContent("导入丹方");
    expect(within(firstArticle!).getByRole("status")).toHaveTextContent(
      "已导入丹方：Skill one",
    );
    expect(within(secondArticle!).getByRole("status")).toHaveTextContent(
      "丹方归档待读取内容总量超过 5 MiB 安全上限 请缩小 SKILL.md，或改用只包含所需丹方的子目录链接。",
    );
  });

  it("retains per-repo success and error notices across remount without stale ownership", async () => {
    const first = deferred<SkillRecord>();
    const second = deferred<SkillRecord>();
    const pending = [first, second];
    const reports: Array<(stage: SkillImportStage) => void> = [];
    let call = 0;
    const onImport = vi.fn(
      (_url: string, onProgress?: (stage: SkillImportStage) => void) => {
        const promise = pending[call++];
        if (!promise) throw new Error("unexpected third import");
        if (onProgress) reports.push(onProgress);
        return promise.promise;
      },
    );
    const firstView = renderMarket(onImport);

    const firstButton = within(
      (await screen.findByText("owner/one")).closest("article")!,
    ).getByRole("button", { name: "导入丹方" });
    fireEvent.click(firstButton);
    expect(onImport).toHaveBeenCalledTimes(1);
    expect(firstButton).toBeDisabled();

    firstView.unmount();
    const remountedPayload = makePayload();
    remountedPayload.items[0] = {
      ...remountedPayload.items[0],
      url: "https://github.com/Owner/One.git",
    };
    const activeView = renderMarket(onImport, remountedPayload);
    const remountedArticle = (await screen.findByText("owner/one")).closest("article");
    const remountedButton = within(remountedArticle!).getByRole("button", {
      name: "下载归档...",
    });
    expect(remountedButton).toBeDisabled();
    fireEvent.click(remountedButton);
    expect(onImport).toHaveBeenCalledTimes(1);

    act(() => reports[0]?.("extracting"));
    expect(remountedButton).toHaveTextContent("解包丹方...");

    await act(async () => {
      first.resolve(makeSkill("one"));
      await Promise.resolve();
    });
    await waitFor(() => expect(remountedButton).toBeEnabled());
    expect(within(remountedArticle!).getByRole("status")).toHaveTextContent(
      "已导入丹方：Skill one",
    );
    activeView.unmount();

    const returnedPayload = makePayload();
    returnedPayload.items[0] = {
      ...returnedPayload.items[0],
      url: "https://github.com/owner/one",
    };
    const returnedView = renderMarket(onImport, returnedPayload);
    const returnedArticle = (await screen.findByText("owner/one")).closest("article");
    const returnedButton = within(returnedArticle!).getByRole("button", {
      name: "导入丹方",
    });
    expect(returnedButton).toBeEnabled();
    expect(within(returnedArticle!).getByRole("status")).toHaveTextContent(
      "已导入丹方：Skill one",
    );

    fireEvent.click(returnedButton);
    fireEvent.click(returnedButton);
    expect(onImport).toHaveBeenCalledTimes(2);
    expect(returnedButton).toBeDisabled();
    expect(returnedButton).toHaveTextContent("下载归档...");
    expect(within(returnedArticle!).queryByRole("status")).not.toBeInTheDocument();

    act(() => reports[0]?.("importing"));
    expect(returnedButton).toHaveTextContent("下载归档...");

    act(() => second.reject(new Error("second import failed")));
    await waitFor(() => expect(returnedButton).toBeEnabled());
    expect(returnedButton).toHaveTextContent("导入丹方");
    expect(within(returnedArticle!).getByRole("status")).toHaveTextContent(
      "second import failed",
    );
    returnedView.unmount();

    renderMarket(onImport, returnedPayload);
    const errorArticle = (await screen.findByText("owner/one")).closest("article");
    expect(within(errorArticle!).getByRole("button", { name: "导入丹方" })).toBeEnabled();
    expect(within(errorArticle!).getByRole("status")).toHaveTextContent(
      "second import failed",
    );
  });
});
